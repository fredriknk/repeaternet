use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use geo::{
    Area, BooleanOps, BoundingRect, Centroid, Intersects, LineString, MapCoords, MultiPolygon,
    Polygon,
};
use repeaternet_terrain::{Bounds, LonLat, Point, SourceCrs, TerrainCrs, Transformer};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    invalid,
    kartverket::{WcsConfig, WcsService},
    Result,
};

use super::{
    atomic_write, hash,
    local::{plain_directory, Inventory},
    schema::{env_reference, parse_crs, rectangle, validate},
    Coverage, CrsRule, CustomFile, LocalFileInfo, MapLayer, Product, ProductDefinition,
    TerrainProvider, ValidationIssue,
};

const BUILTINS: &str = include_str!("../builtin_providers.json");

fn builtin_file() -> &'static CustomFile {
    static FILE: OnceLock<CustomFile> = OnceLock::new();
    FILE.get_or_init(|| {
        let json = serde_json::from_str(BUILTINS).expect("embedded providers are JSON");
        validate(&json, &CustomFile::default()).expect("embedded provider definitions are valid")
    })
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SourceChoice {
    pub source: String,
    pub fallback: bool,
    pub dom_source: String,
}

impl Default for SourceChoice {
    fn default() -> Self {
        Self {
            source: "auto".into(),
            fallback: true,
            dom_source: "auto".into(),
        }
    }
}

impl SourceChoice {
    pub fn wants_dom(&self) -> bool {
        self.dom_source != "none"
    }

    pub fn dom_pin(&self) -> Option<&str> {
        (!matches!(self.dom_source.as_str(), "auto" | "none")).then_some(&self.dom_source)
    }

    fn pin(&self, product: Product) -> Option<&str> {
        if product == Product::Dom && self.dom_source != "auto" {
            Some(&self.dom_source)
        } else {
            (self.source != "auto").then_some(&self.source)
        }
    }

    fn allows_fallback(&self, product: Product) -> bool {
        self.fallback && (product == Product::Dtm || self.dom_source == "auto")
    }
}

#[derive(Clone)]
pub struct ProviderRegistry {
    terrain: Vec<TerrainProvider>,
    basemaps: Vec<MapLayer>,
    custom: CustomFile,
    fingerprint: String,
    file: PathBuf,
    errors: Vec<ValidationIssue>,
    local_root: PathBuf,
    local: BTreeMap<String, std::result::Result<Inventory, String>>,
}

impl ProviderRegistry {
    pub fn builtin() -> Self {
        Self::merge(
            PathBuf::from("providers.json"),
            CustomFile::default(),
            Vec::new(),
        )
    }

    pub fn load(data_dir: &Path) -> Result<Self> {
        let file = Self::file_path(data_dir);
        let (custom, errors) = match fs::read(&file) {
            Ok(bytes) => {
                let result = serde_json::from_slice(&bytes)
                    .map_err(|error| {
                        vec![ValidationIssue {
                            path: ".".into(),
                            message: format!(
                                "Invalid JSON at line {}, column {}",
                                error.line(),
                                error.column()
                            ),
                        }]
                    })
                    .and_then(|json| Self::validate_custom(&json));
                match result {
                    Ok(custom) => (custom, Vec::new()),
                    Err(errors) => (CustomFile::default(), errors),
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                (CustomFile::default(), Vec::new())
            }
            Err(error) => return Err(error.into()),
        };
        Ok(Self::merge(file, custom, errors))
    }

    pub fn file_path(data_dir: &Path) -> PathBuf {
        std::env::var_os("RF_PLANNER_PROVIDERS_FILE")
            .map_or_else(|| data_dir.join("providers.json"), PathBuf::from)
    }

    fn merge(file: PathBuf, custom: CustomFile, errors: Vec<ValidationIssue>) -> Self {
        let builtin = builtin_file();
        let mut terrain = builtin.terrain.clone();
        let mut basemaps = builtin.basemaps.clone();
        for entry in &mut terrain {
            entry.enabled &= !custom.disabled_builtins.contains(&entry.id);
        }
        for entry in &mut basemaps {
            entry.enabled &= !custom.disabled_builtins.contains(&entry.id);
        }
        terrain.extend(custom.terrain.clone());
        basemaps.extend(custom.basemaps.clone());
        let local_root = file.with_file_name("local-sources");
        let local: BTreeMap<_, _> = terrain
            .iter()
            .flat_map(|p| [p.products.dtm.as_ref(), p.products.dom.as_ref()])
            .filter_map(|p| match p {
                Some(ProductDefinition::Local(local)) => Some(local.directory.clone()),
                _ => None,
            })
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .map(|segment| {
                let inventory = Inventory::load(&local_root, &local_root.join(&segment))
                    .map_err(|error| error.to_string());
                (segment, inventory)
            })
            .collect();
        let listings: Vec<_> = local
            .iter()
            .map(|(directory, inventory)| {
                (directory, inventory.as_ref().map(|listing| &listing.hash))
            })
            .collect();
        let fingerprint = hash(
            &serde_json::to_vec(&(&terrain, &basemaps, listings)).expect("registry serializes"),
        );
        Self {
            terrain,
            basemaps,
            custom,
            fingerprint,
            file,
            errors,
            local_root,
            local,
        }
    }

    fn local_segment(&self, id: &str, product: Product) -> Result<&str> {
        self.custom
            .terrain
            .iter()
            .find(|p| p.id == id)
            .and_then(|p| p.products.get(product))
            .and_then(|p| match p {
                ProductDefinition::Local(local) => Some(local.directory.as_str()),
                _ => None,
            })
            .ok_or_else(|| invalid("Select a custom local source with this product"))
    }

    pub fn local_directory(&self, id: &str, product: Product) -> Result<PathBuf> {
        let path = self.local_root.join(self.local_segment(id, product)?);
        if plain_directory(&self.local_root)? {
            plain_directory(&path)?;
        }
        Ok(path)
    }

    pub fn local_files(&self, id: &str, product: Product) -> Result<Vec<LocalFileInfo>> {
        let segment = self.local_segment(id, product)?;
        let inventory = self.inventory(segment)?;
        Ok(inventory
            .files
            .iter()
            .map(|tile| tile.info.clone())
            .collect())
    }

    pub(super) fn inventory(&self, segment: &str) -> Result<&Inventory> {
        self.local
            .get(segment)
            .ok_or_else(|| invalid("Local source directory is not registered"))?
            .as_ref()
            .map_err(|error| invalid(error.clone()))
    }

    pub(super) fn coverage_geometry(
        &self,
        provider: &TerrainProvider,
        product: Product,
    ) -> MultiPolygon<f64> {
        if let Some(ProductDefinition::Local(local)) = provider.products.get(product) {
            return self.inventory(&local.directory).map_or_else(
                |_| MultiPolygon::empty(),
                |inventory| {
                    if matches!(provider.coverage, Coverage::Global) {
                        inventory.coverage.clone()
                    } else {
                        inventory
                            .coverage
                            .intersection(&provider.coverage.geometry())
                    }
                },
            );
        }
        provider.coverage.geometry()
    }

    pub(super) fn global_coverage(provider: &TerrainProvider) -> bool {
        provider.kind != super::TerrainKind::Local && matches!(provider.coverage, Coverage::Global)
    }

    pub fn validate_custom(json: &Value) -> std::result::Result<CustomFile, Vec<ValidationIssue>> {
        validate(json, builtin_file())
    }

    pub fn validate_edit(
        &self,
        json: &Value,
    ) -> std::result::Result<CustomFile, Vec<ValidationIssue>> {
        let mut custom = Self::validate_custom(json)?;
        let mut issues = Vec::new();
        for (i, provider) in custom.terrain.iter_mut().enumerate() {
            for (key, value) in &mut provider.headers {
                if value != "***" {
                    continue;
                }
                let stored = self
                    .custom
                    .terrain
                    .iter()
                    .find(|old| old.id == provider.id)
                    .and_then(|old| {
                        old.headers
                            .iter()
                            .find(|(name, _)| name.eq_ignore_ascii_case(key))
                    })
                    .map(|(_, value)| value);
                if let Some(stored) = stored {
                    value.clone_from(stored);
                } else {
                    issues.push(ValidationIssue {
                        path: format!("terrain[{i}].headers.{key}"),
                        message: "There is no stored value for this redacted header".into(),
                    });
                }
            }
        }
        if issues.is_empty() {
            Ok(custom)
        } else {
            Err(issues)
        }
    }

    pub fn save_custom(data_dir: &Path, custom: &CustomFile) -> Result<()> {
        let json = serde_json::to_value(custom).map_err(|error| invalid(error.to_string()))?;
        Self::validate_custom(&json).map_err(|errors| {
            invalid(
                errors
                    .into_iter()
                    .map(|issue| format!("{}: {}", issue.path, issue.message))
                    .collect::<Vec<_>>()
                    .join(", "),
            )
        })?;
        atomic_write(
            &Self::file_path(data_dir),
            &serde_json::to_vec_pretty(&json).map_err(|e| invalid(e.to_string()))?,
        )
    }

    pub fn terrain(&self) -> &[TerrainProvider] {
        &self.terrain
    }

    pub fn basemaps(&self) -> &[MapLayer] {
        &self.basemaps
    }

    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    pub fn view(&self) -> Value {
        let redact = |provider: &mut TerrainProvider| {
            for value in provider.headers.values_mut() {
                if !env_reference(value) {
                    *value = "***".into();
                }
            }
        };
        let terrain: Vec<_> = self
            .terrain
            .iter()
            .cloned()
            .enumerate()
            .map(|(i, mut provider)| {
                redact(&mut provider);
                let mut view = json!(provider);
                view["builtin"] = json!(i < builtin_file().terrain.len());
                view["products"] = json!([Product::Dtm, Product::Dom]
                    .into_iter()
                    .filter(|&p| provider.products.get(p).is_some())
                    .collect::<Vec<_>>());
                view["coverage_bbox"] = json!(provider
                    .coverage
                    .geometry()
                    .bounding_rect()
                    .map(|r| [r.min().x, r.min().y, r.max().x, r.max().y]));
                view
            })
            .collect();
        let mut custom = self.custom.clone();
        for provider in &mut custom.terrain {
            redact(provider);
        }
        json!({ "terrain": terrain, "basemaps": self.basemaps, "custom": custom,
            "file": self.file, "errors": self.errors })
    }

    pub fn provider(&self, id: &str) -> Result<&TerrainProvider> {
        self.terrain
            .iter()
            .find(|p| p.enabled && p.id == id)
            .ok_or_else(|| invalid(format!("Terrain source {id} is not available")))
    }

    pub fn check_choice(&self, choice: &SourceChoice) -> Result<()> {
        if let Some(id) = choice.pin(Product::Dtm) {
            self.provider(id)?;
        }
        self.check_dom_choice(choice)
    }

    pub fn check_dom_choice(&self, choice: &SourceChoice) -> Result<()> {
        if let Some(id) = choice.dom_pin().filter(|id| {
            !self
                .provider(id)
                .is_ok_and(|provider| provider.products.dom.is_some())
        }) {
            return Err(invalid(format!("Clutter source {id} is not available")));
        }
        Ok(())
    }

    pub fn rank(
        &self,
        product: Product,
        footprint: &MultiPolygon<f64>,
        choice: &SourceChoice,
    ) -> Vec<&TerrainProvider> {
        if product == Product::Dom && !choice.wants_dom() {
            return Vec::new();
        }
        let center = centroid(footprint);
        let pin = choice.pin(product);
        let mut candidates: Vec<_> = self
            .terrain
            .iter()
            .filter(|p| p.enabled && p.products.get(product).is_some())
            .filter(|p| pin.is_none_or(|id| choice.allows_fallback(product) || p.id == id))
            .filter_map(|p| {
                if Self::global_coverage(p) {
                    return Some((p, center.is_some()));
                }
                let geometry = self.coverage_geometry(p, product);
                geometry.intersects(footprint).then(|| {
                    let contains = center.is_some_and(|c| {
                        geo::Contains::contains(
                            &geometry,
                            &geo::Point::new(c.longitude, c.latitude),
                        )
                    });
                    (p, contains)
                })
            })
            .collect();
        candidates.sort_by(|(a, a_contains), (b, b_contains)| {
            let pinned = |p: &TerrainProvider| pin == Some(p.id.as_str());
            pinned(b)
                .cmp(&pinned(a))
                .then(b_contains.cmp(a_contains))
                .then(a.resolution_m.total_cmp(&b.resolution_m))
                .then(b.priority.cmp(&a.priority))
                .then(a.id.cmp(&b.id))
        });
        candidates
            .into_iter()
            .map(|(provider, _)| provider)
            .collect()
    }

    pub fn select_target_crs(&self, area: &MultiPolygon<f64>) -> Result<TerrainCrs> {
        self.target_crs(area, &SourceChoice::default())
    }

    pub fn target_crs(
        &self,
        area: &MultiPolygon<f64>,
        choice: &SourceChoice,
    ) -> Result<TerrainCrs> {
        self.check_choice(choice)?;
        let center = centroid(area).ok_or_else(|| invalid("Download area has no centroid"))?;
        let point = geo::Point::new(center.longitude, center.latitude);
        let area = MultiPolygon(vec![rectangle([
            point.x() - 1e-8,
            point.y() - 1e-8,
            point.x() + 1e-8,
            point.y() + 1e-8,
        ])]);
        if let Some(provider) = self
            .rank(Product::Dtm, &area, choice)
            .into_iter()
            .find(|provider| provider.coverage.contains(center))
        {
            if let Some(ProductDefinition::Wcs(wcs)) = provider.products.dtm.as_ref() {
                let projected: Vec<_> = wcs
                    .crs_codes()
                    .filter_map(|code| match parse_crs(code) {
                        Some(SourceCrs::Projected(crs)) => Some(crs),
                        _ => None,
                    })
                    .collect();
                if provider.crs_rule == Some(CrsRule::NorwayUtm) {
                    let norway = TerrainCrs::for_norway_longitude(center.longitude)?;
                    if projected.contains(&norway) {
                        return Ok(norway);
                    }
                }
                let distance = |zone: u16| {
                    let delta = f64::from(zone) * 6.0 - 183.0 - center.longitude;
                    ((delta + 180.0).rem_euclid(360.0) - 180.0).abs()
                };
                if let Some((crs, _)) = projected
                    .iter()
                    .filter_map(|&crs| crs.utm_zone().map(|z| (crs, distance(z))))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                {
                    return Ok(crs);
                }
                if let Some(&crs) = projected.first() {
                    return Ok(crs);
                }
            }
        }
        Ok(TerrainCrs::for_wgs84_location(center)?)
    }

    pub(super) fn dom_source_name(
        &self,
        choice: &SourceChoice,
        primary: Option<&TerrainProvider>,
    ) -> Option<String> {
        choice
            .dom_pin()
            .and_then(|id| self.provider(id).ok())
            .or(primary)
            .map(|provider| provider.name.clone())
    }

    pub(super) fn dom_unavailable_reason(
        &self,
        choice: &SourceChoice,
        empty: bool,
    ) -> Option<String> {
        if !choice.wants_dom() || !empty {
            return None;
        }
        Some(self.dom_source_name(choice, None).map_or_else(
            || "No surface terrain source covers this area".into(),
            |name| format!("{name} has no surface terrain in this area"),
        ))
    }

    pub fn describe_area(&self, area: &MultiPolygon<f64>, choice: &SourceChoice) -> AreaSources {
        let dtm = self.rank(Product::Dtm, area, choice);
        let dom = self.rank(Product::Dom, area, choice);
        let total = area.unsigned_area();
        let share = |geometry: &MultiPolygon<f64>| {
            if total > 0.0 {
                (geometry.unsigned_area() / total).clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        // Each tile prefers the finest provider that covers it, so credit
        // each provider with the part of the area no finer provider covers.
        let primary_shares = |product, ranked: &[&TerrainProvider]| {
            let mut order: Vec<usize> = (0..ranked.len()).collect();
            order.sort_by(|&a, &b| {
                let pinned = |index: usize| choice.pin(product) == Some(ranked[index].id.as_str());
                pinned(b)
                    .cmp(&pinned(a))
                    .then(ranked[a].resolution_m.total_cmp(&ranked[b].resolution_m))
                    .then(ranked[b].priority.cmp(&ranked[a].priority))
                    .then(a.cmp(&b))
            });
            let mut uncovered = area.clone();
            let mut shares = vec![0.0; ranked.len()];
            for index in order {
                let coverage = self.coverage_geometry(ranked[index], product);
                shares[index] = share(&uncovered.intersection(&coverage));
                uncovered = uncovered.difference(&coverage);
            }
            (shares, share(&uncovered))
        };
        let (dtm_shares, dtm_uncovered) = primary_shares(Product::Dtm, &dtm);
        let (dom_shares, dom_uncovered) = primary_shares(Product::Dom, &dom);
        let mut sources = Vec::new();
        for (product, ranked, shares) in [
            (Product::Dtm, &dtm, &dtm_shares),
            (Product::Dom, &dom, &dom_shares),
        ] {
            for (provider, &primary_share) in ranked.iter().zip(shares) {
                let coverage_share = if Self::global_coverage(provider) {
                    1.0
                } else {
                    share(&area.intersection(&self.coverage_geometry(provider, product)))
                };
                sources.push(AreaSource {
                    source: SourceInfo::new(provider, product),
                    coverage_share,
                    primary_share,
                    role: if primary_share >= PRIMARY_SHARE_MINIMUM {
                        SourceRole::Primary
                    } else {
                        SourceRole::Fallback
                    },
                });
            }
        }
        let percent = |value: f64| format!("{:.0}%", (value * 100.0).max(1.0));
        let primaries: Vec<(&TerrainProvider, f64)> = {
            let mut list: Vec<_> = dtm
                .iter()
                .zip(&dtm_shares)
                .filter(|(_, share)| **share >= PRIMARY_SHARE_MINIMUM)
                .map(|(provider, share)| (*provider, *share))
                .collect();
            list.sort_by(|a, b| b.1.total_cmp(&a.1));
            list
        };
        let summary = if dtm.is_empty() {
            "No ground terrain source covers this area".to_owned()
        } else {
            let several = primaries.len() > 1;
            let mut parts: Vec<String> = primaries
                .iter()
                .map(|(provider, share)| {
                    let with_surface = dom
                        .iter()
                        .zip(&dom_shares)
                        .any(|(p, s)| p.id == provider.id && *s >= PRIMARY_SHARE_MINIMUM);
                    let mut text = format!(
                        "{} · {} m {}",
                        provider.name,
                        provider.resolution_m,
                        if with_surface {
                            "ground and surface"
                        } else {
                            "ground"
                        }
                    );
                    if provider.surface_model {
                        text.push_str(" (surface model)");
                    }
                    if several {
                        text.push_str(&format!(" for {} of the area", percent(*share)));
                    }
                    text
                })
                .collect();
            if dtm_uncovered >= PRIMARY_SHARE_MINIMUM {
                parts.push(format!(
                    "no source covers {} of the area",
                    percent(dtm_uncovered)
                ));
            }
            let mut summary = parts.join("; ");
            if let Some((fallback, _)) = dtm
                .iter()
                .zip(&dtm_shares)
                .find(|(_, share)| **share < PRIMARY_SHARE_MINIMUM)
            {
                summary.push_str(&format!(". No-data gaps fall back to {}", fallback.name));
            }
            summary
        };
        let dom_source_name = self.dom_source_name(choice, dom.first().copied());
        let dom_unavailable_reason = self.dom_unavailable_reason(choice, dom.is_empty());
        AreaSources {
            sources,
            dom_source_name,
            dom_unavailable_reason,
            dom_uncovered_share: choice.dom_pin().map(|_| dom_uncovered),
            dom_available: !dom.is_empty(),
            summary,
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct SourceInfo {
    pub id: String,
    pub name: String,
    pub product: Product,
    pub resolution_m: f64,
    pub surface_model: bool,
    pub attribution: String,
}

impl SourceInfo {
    pub(super) fn new(provider: &TerrainProvider, product: Product) -> Self {
        Self {
            id: provider.id.clone(),
            name: provider.name.clone(),
            product,
            resolution_m: provider.resolution_m,
            surface_model: provider.surface_model,
            attribution: provider.attribution.clone(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct AreaSource {
    #[serde(flatten)]
    pub source: SourceInfo,
    /// Share of the area inside this provider's coverage.
    pub coverage_share: f64,
    /// Share of the area where this provider is the finest covering source.
    pub primary_share: f64,
    pub role: SourceRole,
}

/// Below this share of the area a provider is treated as a fallback only.
const PRIMARY_SHARE_MINIMUM: f64 = 0.001;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceRole {
    /// Supplies elevation for part of the area.
    Primary,
    /// Only fills no-data gaps left by primary sources.
    Fallback,
}

#[derive(Debug, Serialize)]
pub struct AreaSources {
    pub sources: Vec<AreaSource>,
    pub dom_available: bool,
    pub dom_source_name: Option<String>,
    pub dom_unavailable_reason: Option<String>,
    pub dom_uncovered_share: Option<f64>,
    pub summary: String,
}

pub fn centroid(area: &MultiPolygon<f64>) -> Option<LonLat> {
    let bounds = area.bounding_rect()?;
    let center = if bounds.width() > 180.0 {
        area.map_coords(|mut p| {
            if p.x < 0.0 {
                p.x += 360.0;
            }
            p
        })
        .centroid()?
    } else {
        area.centroid()?
    };
    Some(LonLat {
        longitude: wrap_lon(center.x()),
        latitude: center.y(),
    })
}

fn wrap_lon(x: f64) -> f64 {
    (x + 180.0).rem_euclid(360.0) - 180.0
}

pub fn tile_footprint(transform: &Transformer, bounds: Bounds) -> Result<MultiPolygon<f64>> {
    geographic_footprint(transform, &MultiPolygon(vec![rectangle(bounds.as_array())]))
}

/// Densify projected edges before transforming and split rings at ±180°.
pub fn geographic_footprint(
    transform: &Transformer,
    geometry: &MultiPolygon<f64>,
) -> Result<MultiPolygon<f64>> {
    let mut output = Vec::new();
    for poly in geometry {
        let ring = |line: &LineString<f64>, start: Option<f64>| -> Result<LineString<f64>> {
            let mut coords = Vec::new();
            let mut reference = start;
            for edge in line.lines() {
                let steps = (edge.dx().hypot(edge.dy()) / 2_000.0)
                    .ceil()
                    .clamp(1.0, 512.0) as u32;
                for i in 0..steps {
                    let t = f64::from(i) / f64::from(steps);
                    let loc = transform.reverse(Point {
                        x: edge.start.x + t * edge.dx(),
                        y: edge.start.y + t * edge.dy(),
                    })?;
                    let lon = reference
                        .map_or(loc.longitude, |last| last + wrap_lon(loc.longitude - last));
                    coords.push((lon, loc.latitude));
                    reference = Some(lon);
                }
            }
            Ok(LineString::from(coords))
        };
        let exterior = ring(poly.exterior(), None)?;
        let reference = exterior.0.first().map(|c| c.x);
        let interiors = poly
            .interiors()
            .iter()
            .map(|line| ring(line, reference))
            .collect::<Result<Vec<_>>>()?;
        let polygon = Polygon::new(exterior, interiors);
        let Some(bounds) = polygon.bounding_rect() else {
            continue;
        };
        if bounds.min().x >= -180.0 && bounds.max().x <= 180.0 {
            output.push(polygon);
            continue;
        }
        let min_cell = ((bounds.min().x + 180.0) / 360.0).floor() as i32;
        let max_cell = ((bounds.max().x + 180.0) / 360.0).floor() as i32;
        for cell in min_cell..=max_cell {
            let shift = f64::from(cell) * 360.0;
            let clip = rectangle([-180.0 + shift, -90.0, 180.0 + shift, 90.0]);
            output.extend(
                polygon
                    .intersection(&clip)
                    .map_coords(|mut p| {
                        p.x -= shift;
                        p
                    })
                    .0,
            );
        }
    }
    Ok(MultiPolygon(output))
}

pub(crate) fn legacy_kartverket_services() -> WcsConfig {
    let provider = builtin_file()
        .terrain
        .iter()
        .find(|p| p.id == "kartverket-nhm")
        .expect("Kartverket built-in");
    let (Some(ProductDefinition::Wcs(dtm)), Some(ProductDefinition::Wcs(dom))) =
        (&provider.products.dtm, &provider.products.dom)
    else {
        unreachable!("Kartverket WCS built-in");
    };
    let services: BTreeMap<_, _> = dtm
        .per_crs
        .iter()
        .map(|(crs, d)| {
            let s = &dom.per_crs[crs];
            (
                crs.clone(),
                WcsService {
                    dtm_endpoint: d.endpoint.clone(),
                    dtm_coverage: d.coverage.clone(),
                    dom_endpoint: s.endpoint.clone(),
                    dom_coverage: s.coverage.clone(),
                },
            )
        })
        .collect();
    WcsConfig { services }
}
