//! Local source files and their metadata, captured with the registry snapshot.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

use geo::{BoundingRect, LineString, MultiPolygon, Polygon};
use repeaternet_terrain::{FileSource, SourceCrs, SourceRaster, Transformer};
use serde::Serialize;

use crate::{invalid, Result};

use super::{geographic_footprint, hash, schema::rectangle};

pub fn linked(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT
    }
    #[cfg(not(windows))]
    metadata.file_type().is_symlink()
}

pub fn valid_local_filename(name: &str) -> bool {
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    // Reject Windows device names and aliases even when the server runs on Unix.
    let device = stem
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_lowercase();
    !matches!(device.as_str(), "con" | "prn" | "aux" | "nul")
        && !device
            .strip_prefix("com")
            .or_else(|| device.strip_prefix("lpt"))
            .is_some_and(|suffix| {
                suffix.len() == 1 && suffix.as_bytes()[0].is_ascii_digit()
                    || matches!(suffix, "¹" | "²" | "³")
            })
        && !stem.trim().is_empty()
        && !name.starts_with(' ')
        && !name.contains("..")
        && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !name.chars().any(char::is_control)
        && (ext.eq_ignore_ascii_case("tif") || ext.eq_ignore_ascii_case("tiff"))
}

pub(super) fn plain_directory(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() && !linked(&meta) => Ok(true),
        Ok(_) => Err(invalid(
            "Local source directory must be a regular directory",
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LocalFileInfo {
    pub name: String,
    pub bytes: u64,
    pub crs: Option<String>,
    pub resolution_m: Option<f64>,
    /// West, south, east, north in WGS84 degrees.
    pub bounds: Option<[f64; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
struct Stamp {
    name: String,
    bytes: u64,
    modified: SystemTime,
}

impl Stamp {
    fn read(path: &Path, name: String) -> Result<Option<Self>> {
        let meta = match fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        if !meta.is_file() || linked(&meta) {
            return Ok(None);
        }
        Ok(Some(Self {
            name,
            bytes: meta.len(),
            modified: meta.modified()?,
        }))
    }
}

#[derive(Clone)]
pub(super) struct Inventory {
    pub files: Arc<[LocalTile]>,
    pub coverage: MultiPolygon<f64>,
    pub hash: String,
}

pub(super) struct LocalTile {
    path: PathBuf,
    stamp: Stamp,
    pub info: LocalFileInfo,
    pub footprint: MultiPolygon<f64>,
}

impl Inventory {
    pub fn load(root: &Path, directory: &Path) -> Result<Self> {
        let mut files = Vec::new();
        if plain_directory(root)? && plain_directory(directory)? {
            for entry in fs::read_dir(directory)? {
                let entry = entry?;
                let Ok(name) = entry.file_name().into_string() else {
                    continue;
                };
                if !valid_local_filename(&name) {
                    continue;
                }
                let path = entry.path();
                let Some(stamp) = Stamp::read(&path, name)? else {
                    continue;
                };
                let mut tile = LocalTile {
                    path,
                    info: LocalFileInfo {
                        name: stamp.name.clone(),
                        bytes: stamp.bytes,
                        crs: None,
                        resolution_m: None,
                        bounds: None,
                        error: None,
                    },
                    stamp,
                    footprint: MultiPolygon::empty(),
                };
                match inspect(&tile.path, false) {
                    Ok((crs, resolution, footprint)) => {
                        tile.info.crs = Some(crs);
                        tile.info.resolution_m = Some(resolution);
                        tile.info.bounds = footprint
                            .bounding_rect()
                            .map(|r| [r.min().x, r.min().y, r.max().x, r.max().y]);
                        tile.footprint = footprint;
                    }
                    Err(error) => tile.info.error = Some(error.to_string()),
                }
                tile.check()?;
                files.push(tile);
            }
            files.sort_by(|a, b| a.info.name.cmp(&b.info.name));
        }
        let coverage = geo::unary_union(files.iter().flat_map(|tile| tile.footprint.iter()));
        let stamps: Vec<_> = files.iter().map(|tile| &tile.stamp).collect();
        let hash =
            hash(&serde_json::to_vec(&(directory, stamps)).expect("file listing serializes"));
        Ok(Self {
            files: files.into(),
            coverage,
            hash,
        })
    }
}

impl LocalTile {
    pub fn check(&self) -> Result<()> {
        let directory = self.path.parent().expect("local product directory");
        let root = directory.parent().expect("local sources root");
        if plain_directory(root)?
            && plain_directory(directory)?
            && Stamp::read(&self.path, self.stamp.name.clone())?.as_ref() == Some(&self.stamp)
        {
            Ok(())
        } else {
            Err(invalid("Local source files changed; estimate again"))
        }
    }

    pub fn raster(&self, resolution: f64, latitude: f64) -> Result<SourceRaster> {
        self.check()?;
        open(&self.path, resolution, latitude)
    }
}

fn open(path: &Path, resolution: f64, latitude: f64) -> Result<SourceRaster> {
    let file = FileSource::open(path).map_err(|error| invalid(error.to_string()))?;
    Ok(SourceRaster::open(Arc::new(file), resolution, latitude)?)
}

/// Validate all native blocks before publishing a staged upload.
pub fn validate_local_upload(path: &Path) -> Result<()> {
    inspect(path, true).map(|_| ())
}

fn inspect(path: &Path, validate: bool) -> Result<(String, f64, MultiPolygon<f64>)> {
    let raster = open(path, 0.0, 0.0)?;
    let points = raster.footprint();
    if points.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
        return Err(invalid("GeoTIFF has non-finite bounds"));
    }
    let shape = match raster.crs() {
        SourceCrs::Projected(crs) => geographic_footprint(
            &Transformer::new(crs)?,
            &MultiPolygon(vec![Polygon::new(
                LineString::from(points.map(|p| (p.x, p.y)).to_vec()),
                vec![],
            )]),
        )?,
        SourceCrs::Geographic(_) => {
            let west = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
            let east = points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
            let south = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
            let north = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
            const EDGE_TOLERANCE: f64 = 1e-7;
            if south < -90.0 - EDGE_TOLERANCE
                || north > 90.0 + EDGE_TOLERANCE
                || east - west > 360.0 + EDGE_TOLERANCE
            {
                return Err(invalid(
                    "GeoTIFF bounds are outside the geographic CRS range",
                ));
            }
            let width = (east - west).min(360.0);
            let south = south.max(-90.0);
            let north = north.min(90.0);
            let west = (west + 180.0).rem_euclid(360.0) - 180.0;
            let mut polygons = vec![rectangle([west, south, (west + width).min(180.0), north])];
            if west + width > 180.0 {
                polygons.push(rectangle([-180.0, south, west + width - 360.0, north]));
            }
            MultiPolygon(polygons)
        }
    };
    let bounds = shape
        .bounding_rect()
        .ok_or_else(|| invalid("GeoTIFF footprint is empty"))?;
    if validate {
        raster.validate_pixels()?;
    }
    let resolution = raster.resolution_m_at_latitude(bounds.center().y);
    Ok((raster.crs().to_string(), resolution, shape))
}
