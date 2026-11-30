# RepeaterNet user guide

RepeaterNet plans terrain-aware radio links between two locations and estimates
where a handheld could use the resulting mesh. **1 Route** sets up the link,
**2 Coverage** shows live handheld coverage around every site, and **3 Scenarios** tests changes and
assesses places you care about. Use **Map** to edit the plan and **Analysis** to
read the result. The examples use a roughly 29 km route across Nordmarka, from
Oslo to Harestua. A certified route meets the configured model checks. Verify
critical links in the field before choosing installation sites.

![Desktop dashboard showing endpoints, certified repeater links and the route setup panel](images/dashboard-route-overview.png)

## Contents

- [Installation and launch](#installation-and-launch)
- [Projects and saving](#projects-and-saving)
- [Route setup](#route-setup)
- [Editing on the map](#editing-on-the-map)
- [Running a search and managing jobs](#running-a-search-and-managing-jobs)
- [Reading Analysis](#reading-analysis)
- [Route exports](#route-exports)
- [Coverage](#coverage)
- [Location inspection](#location-inspection)
- [Scenarios and targets](#scenarios-and-targets)
- [Coverage exports and reports](#coverage-exports-and-reports)
- [Terrain and coordinates](#terrain-and-coordinates)
- [Data sources](#data-sources)
- [Road filter](#road-filter)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Mobile layout](#mobile-layout)
- [Interpreting RF results](#interpreting-rf-results)
- [Limitations](#limitations)
- [Troubleshooting](#troubleshooting)

## Installation and launch

Follow the [installation and launch instructions](../README.md) for your
platform. By default the server listens at **http://127.0.0.1:8000/**. If the
browser does not open, use the address printed by the server. If the operator
configured an access token, enter it in **Access token** and choose **Sign in**.
On your own device, select **Keep me signed in for 30 days** to stay signed in
when you reopen the browser. The browser must keep cookies for the same server
address. On a token-protected server, anyone who signs in sees the same projects
and archived projects, including those created in older browser workspaces.

![Sign-in form asking for the server access token](images/token-sign-in.png)

## Projects and saving

Choose a project in the top bar or use **＋ New**, give it a **Project name**
and choose **Create**. A new project starts with example coordinates near Oslo.
Plan edits save automatically. The top bar shows saving or saved status, with
workspace storage usage when available. If saving fails, correct any invalid
fields or restore the connection, then choose **Retry save**. Every browser that
opens the server shares the project list, archived projects and saved files.
Each browser profile remembers its own active project, and different
projects can run calculations at the same time. Tabs in the same browser
profile share that selection. If someone saves a newer plan for the project
you are editing, the planner blocks your stale save. Choose **Reload project**
to discard your unsaved edits and open the latest saved plan.

![Project selector, New button, project menu and saved status in the top bar](images/project-top-bar.png)

Open **⋯** for project actions.

| Control | What it does |
| --- | --- |
| **Rename…** | Changes the current project's display name. |
| **Duplicate** | Opens a copy with the current saved plan and terrain. Calculations can be run separately in the copy. |
| **Recover previous save** | Restores the previous saved plan revision and makes the current revision the recovery copy. This appears when a previous revision exists. |
| **Export plan file** | Downloads a portable `route.webplan.json` with settings, sites, policies and targets. Terrain and computed results are separate. |
| **Data sources…** | Manage the terrain providers and map layers available to all projects on this server. |
| **Import plan file…** | Opens the plan JSON and saves its settings and sites in the current project. Wait for the save confirmation before reloading. If saving fails, the top bar offers **Retry save**. Import into a new project to keep both plans. Load matching terrain as needed. |
| **Archive** | Removes the project from the active list and keeps its saved data. The dashboard switches to another project or creates a replacement. |
| **Archived projects** → **Restore** | Returns an archived project to the active list and opens it. |
| **Delete permanently…** | Deletes the selected project's stored data after confirmation. |
| **Clear saved RF calculations** | Clears cached link calculations for this workspace. Later RF searches may have more work to do. Terrain providers and Overpass downloads have their own shared caches. |

![Project menu with recovery, plan import and export, data sources, archive, delete and RF cache actions](images/project-menu.png)

![Archived project expanded with its Restore button](images/project-archived.png)

Projects and saved coverage runs live on the server, so a new browser, a
cleared cookie or a server restart still shows the same projects. To give each
browser profile its own private project list instead, start the server with
`--private-sessions`. Downloaded terrain is shared by every project in either
mode: a project links to the tiles in the shared cache instead of copying them,
so preparing terrain for an area that is already cached downloads nothing. A
compact route summary survives a server
restart. Rerun the saved plan to rebuild full route profiles and restore the
certified route for current analysis. Saved coverage runs can be opened separately.

## Route setup

In **1 Route**, open each step by its heading. The collapsed summaries show what
you set. The readiness card offers **Review endpoints**, **Open terrain setup**
or **Review terrain gaps** when it needs your attention. For a first search,
**Endpoints** and ground **Terrain** are enough to get started.

### Endpoints

**Planning mode** defaults to **Endpoints (A→B)**.
Enter WGS84 latitude and longitude, separated by a comma, in **Start point** (A)
and **Destination** (B). You can also use **A** or **B** in the step, **Set A**
or **Set B** on the map, or drag either pin. Check where both pins landed.

![Endpoints step with latitude and longitude for the Oslo and Harestua endpoints](images/route-endpoints.png)

### Mesh and named clients

Choose **Mesh** in **Planning mode** to connect two or more named clients.
The step changes to **Clients**. Use **Add on map** and click a location, or
choose **Add by coordinates**. Enter a name and antenna height for each client.
Each client appears as a named diamond. Drag it to move it, or right-click
(long-press on touch, Shift+F10 with the marker focused) to edit it. You can
also edit or remove it from the list. **Undo** reverses each edit. Switching to
**Endpoints (A→B)** keeps your client list and restores your A/B locations.

![The Clients step with Frank, Bob and Alice, their antenna heights and their edit controls](images/mesh-clients.png)

Choose **Show coverage** or **Hide coverage** from a client's map menu to
toggle its live handheld coverage. In **2 Coverage**, the **Named clients**
source group contains their coverage controls.

Choose **Find mesh** after placing your clients. Downloads cover the area
around the clients and required routers, plus the search buffer. Every client
pair must have a working path. Clients can use a direct link or relay through
routers. Clients never relay for each other.

In **1 Route → Search**, set **Minimum link margin** for a mesh without paint.
The default is 10 dB, the start of the strong margin band. Connected meshes
that meet the preference rank first. Within each group the planner favours
fewer new routers, a stronger weakest link and a smaller largest hop count.
Set the preference to 0 dB to rank all passing meshes by fewest new routers
first. The new-router limit counts sites added by the search, and **Maximum
hops** applies to each client pair.

In **Analysis**, check whether all clients are connected, the number of new
routers needed, the weakest link and the largest pair hop count. The
**Client pairs** table shows each named path and its weakest margin. The
alternatives omit installations that use more routers without gaining margin
or reducing hops. If no mesh is found, use the verdict's **Review** button to
open the suggested limit. Switching planning modes clears the displayed
result. Select an alternative or open a link profile in **Analysis**. CSV
includes the named sites on every mesh link, GeoJSON includes sites, links and
pair paths, and plan JSON includes the client list and any current certified
mesh topology. Importing a plan restores its inputs for a fresh search.

![The mesh client-pair table showing direct and relayed paths with hop counts and margins](images/mesh-client-pairs.png)

### Paint a coverage area

In **1 Route**, select **Mesh**. Choose **Paint coverage area** in the
**Clients** step or **Paint** on the map toolbar. Pick a brush size, then drag over
the places where a handheld needs service. Use **Erase** to trim the
area. With keyboard focus on the map, pan with the arrow keys and press
Enter to use the brush at the map centre. Press Esc or choose **Cancel**
to leave paint mode. Each stroke is one undoable edit. **Clear painted
area** in the Clients step is also undoable.

![Paint mode on the Oslo terrain map with the brush, eraser and painted coverage area](images/mesh-paint-map.png)

Set **Target share** and **Handheld margin** in the Clients step. For
example, 90% at 5 dB asks for two-way handheld coverage with at least
5 dB of usable margin in 90% of the painted cells. **Edit handheld
radio settings** opens the shared **2 Coverage → Handheld** settings.
The project saves the painted area and target. You can switch to A/B and
return to the same paint.

Choose **Find mesh** to search with or without named clients. The default
**Paint search buffer** is 3,000 m. Change it in **Search → Advanced search
limits**. It applies around the painted area, named clients and required
routers. When installations meet the target, the planner prefers fewer new
routers. At the same router counts it favours more covered cells, then new
sites closer to the painted cells. Connected clients
that cover the area can satisfy the target on their own. Every included router
must belong to the connected mesh, and named clients must connect within the
configured pairwise hop limit.
Review the predicted share in **Analysis**. If coverage falls short,
the best connected result found shows the shortfall. Open **Map legend**
to identify the outlined painted area and dashed uncovered patches.

![Mesh analysis with named clients and a painted coverage shortfall](images/mesh-paint-analysis.png)

The paint tool uses fixed cells of roughly 125 m per side around Oslo.
Keep a sketch to 1,024 cells and within 120 cells across in either
direction. The map names the limit reached when it rejects a stroke.
The planner uses a coarse prediction to shortlist meshes, then
checks each painted cell centre against the selected sites using the live
two-way model at 30 m detail and a 20 km radius. Cells that no selected site
reaches at the requested margin appear as dashed patches. To compare the
verdict with live coverage, use those same display settings and show the
selected sites.

### Terrain

**Terrain source** defaults to **Automatic · best available**. The status below
the selector describes which providers cover the route and which may fill gaps.
Choose a specific provider to prefer it, then use **Fill gaps from other
sources** to control whether the planner can use other providers as needed.

**Clutter source (DOM)** defaults to **Automatic · best available**. It follows
the terrain source and gap-filling settings when choosing eligible surface
models. You can select a specific surface model independently, including a
custom WCS or local GeoTIFF source. A specific clutter source leaves gaps where
it lacks data. The estimate reports how many pixels fall outside its coverage.
Choose **None · no terminal clutter** to prepare ground terrain only.
Surface elevations describe trees and buildings around sites that use P.2108
terminal clutter. The default diffraction setting uses ground elevations.
Prepare terrain again after changing the source. A specific source or
**None** replaces earlier downloaded surface tiles.

If a terrain check overlaps a save and the route inputs change, the planner
checks terrain again once the save finishes.

Choose **Estimate terrain**. Review the tile count, effective resolution,
space needed on the server, and sources. The download size counts only tiles
that still need fetching. When all tiles are already in the server's shared
cache, **Use cached terrain tiles** installs them in the project without a
download. Otherwise, choose **Download terrain** to confirm the fetch. If you
start with **Find repeater route**, the same review can also start the search as
soon as the tiles are ready.

Under **Download options**, **Requested resolution · m** defaults to 10 m.
**Coarsen automatically to stay within the pixel budget** allows larger pixels
when needed. When no surface elevation is available, the Terrain step explains
why and the estimate includes ground tiles only.

Expand **Upload your own terrain files** to use local GeoTIFFs. **＋ Add ground
terrain** accepts bare-earth DTM tiles. **＋ Add surface terrain** accepts optional
DOM tiles for mapped surface obstacles. Each tile can be up to 512 MiB. Use
**Clear** beside the corresponding set to remove its workspace copy. Check the
confirmation for any additional coverage terrain that will also be cleared.
See [terrain and coordinates](#terrain-and-coordinates) for the file and map details.

![Terrain step with automatic source selection and an inline estimate of three Kartverket ground tiles](images/route-terrain.png)

![Combined estimate dialog listing Kartverket NHM as the source, with Download and find route](images/kartverket-estimate.png)

![Local GeoTIFF upload controls and readiness check, with one ground tile installed](images/route-terrain-upload.png)

### Routers

Use **Find nearby MeshCore routers** to refresh the CoreScope catalog for the
current corridor. New feed entries start **Excluded**. Refreshing preserves saved
policies and marks entries missing from the latest feed as stale. The list shows
activity, last heard and distance from the route where available. Missing antenna
data uses your repeater assumptions. Feed activity is evidence of reported use.
The RF search still evaluates each link. **Help: existing and proposed routers**
explains what the feed and saved entries mean.

- Narrow the list with **Find by name or ID**, **Activity** or **Search policy**.
  **Activity** offers **Any activity**, **Relay active**, **Heard within 7 days**
  and **Active and heard within 7 days**. **Search policy** offers **Any policy**,
  **Optional**, **Required** and **Excluded**.
- Set a policy in each row. **Optional** allows the site to compete, **Required**
  includes it in the search constraints, and **Excluded** takes it out of the
  search while keeping the entry. **Show** centers the map on the router.
- **Mark … matches optional** and **Exclude … included matches** act on the
  matching set across the whole filtered list, including rows below the scroll.
  The count next to the buttons describes the scope.

![CoreScope lookup with search, activity and policy filters and bulk actions](images/route-router-controls.png)

![CoreScope router rows with Required, Optional and Excluded policies](images/route-meshcore.png)

To record observed MeshCore links over time, run the separate CoreScope
capture utility. It saves receptions in SQLite and shows them on a local live
map. Each CoreScope instance has its own capture file and a dashboard labelled
with its host. **Capture totals** includes TRACE hops with SNR and observer
neighbour-report rows. See the [CoreScope capture guide](../rust/crates/corescope-capture/README.md).

To collect Meshtastic RF measurements or view measured links together, use
the separate `meshtastic-capture` utility. Its **Measured links** viewer
opens at `http://127.0.0.1:8795/` and reads the capture databases while
collection runs. Filter the map by network, source, band, preset, evidence,
time window or position precision. Suspect links (zero SNR, old firmware or
endpoints over 300 km apart, usually MQTT-bridged neighbours) are hidden by
default; clear **Hide suspect links** to show them. See the [Meshtastic capture and viewer guide](../rust/crates/meshtastic-capture/README.md).
Import worldwide 400–406 MHz radiosonde measurements with [sondehub-import](../rust/crates/sondehub-import/README.md), then select **Radiosonde** and **Last week** in the measured-links viewer.

For a site you want to try, use **Place proposed router on map** or expand
**Add a proposed router by coordinates**. Enter **Latitude**, **Longitude** and
**Antenna height · m**, then choose **Add router at coordinates**. A site placed
on the map starts at the configured repeater height. The coordinate form starts
at 10 m and accepts 0.1–1,000 m. Proposed sites start **Optional** and are named
**P1**, **P2** and so on. The same name labels the site's hexagonal marker on the
map, its row and its hops in **Analysis**. Use the site row or marker to change
**Name**, **Antenna height · m** or **Use in search**. To move
it from the list, edit **Latitude** and **Longitude**, then choose **Apply
coordinates**. **Show on map** centers the map on the site. **Remove** removes
it from the plan. **Help: proposed routers** explains how to pin a route site.

![A proposed router row with name, height, policy, map and remove controls](images/route-proposed-router.png)

### Radio

Set **Frequency · MHz** for your radios. Under **Transmitter and receiver
specifications**, enter **TX power · dBm**, **Sensitivity · dBm** and **Fade
margin · dB**. Choose **RF propagation + diffraction** or **Strict line of sight
+ Fresnel** in **Link validation**. Under **Antenna & propagation assumptions**,
set **Height AGL · m**, **Gain · dBi** and **Feed loss · dB** for **Endpoint A**,
**Endpoint B** and **Repeaters**. AGL is height above ground level. Each role
also has a **Terminal clutter** setting. The default, **Nearby trees and
buildings (P.2108 from DOM)**, uses the surface height around the site wherever
the project has surface terrain (DOM), and has no effect where it has none.
Choose **None** to turn it off. The DOM comes from the **Clutter source (DOM)**
chosen in the Terrain step. On a proposed or MeshCore router, open **Edit
site** from the sidebar or right-click the map marker to override the repeater
default.

Under **Propagation model**, the default **Diffraction model** is
**Automatic · by terrain**. Route search then uses the engine
that predicted measured MeshCore links best on your route's terrain:

| Route terrain | Route search | Coverage | Model correction |
| --- | --- | --- | --- |
| Bare-earth ground, such as Kartverket in Norway or your own uploaded ground files | Deygout 3-edge | Delta-Bullington | 3 dB |
| Surface model used as ground, such as Copernicus GLO-30 | Delta-Bullington | Delta-Bullington | 8 dB |

Live and saved coverage always use Delta-Bullington, because it can follow a
site while you drag it. To override the choice, select **Deygout 3-edge**,
**Delta-Bullington** or **Bullington** (the previous default). **Diffraction
surface** defaults to **Ground (DTM)**. Using **Surface with trees and buildings
(DOM)** can substantially overestimate diffraction loss. **Model correction**
defaults to **Automatic · by terrain**. Choose **Custom value**
to enter 0–20 dB of extra loss yourself. **Earth k-factor**, **Fresnel
clearance fraction · 0–1** and **Miscellaneous loss · dB** are in the same
assumptions group.

Projects saved before the 2026-11-30 calibration keep the engine and correction
they stored. Select **Automatic** in both fields to use the calibrated
choice.

The starter profile uses 869.5 MHz, 22 dBm transmit power, −130 dBm sensitivity,
a 10 dB fade margin and 0 dB miscellaneous loss. All three antenna defaults are
3 m AGL, 2.15 dBi gain and 1 dB feed loss. Default validation uses propagation
and diffraction, k = 1.0 and 60% Fresnel clearance. See
[interpreting RF results](#interpreting-rf-results) for how these settings are used.

![Radio setup showing frequency, transmitter and receiver specifications, and link validation](images/route-radio.png)

![Endpoint A antenna fields and terminal clutter setting](images/route-radio-antenna.png)

### Search

**Which sites can the route use?** offers **Use existing + proposed**, **Existing
only** and **Proposed only**. The default allows both kinds. Choose a **Route
objective** for how feasible alternatives are ranked.

| Objective | What it prioritizes |
| --- | --- |
| **Fewest hops** | Starts with the route that needs the fewest hops, then prefers the route with fewer new routers when margins are comparable. This is the default. |
| **Fewest new installations** | Keeps the number of routers that still have to be installed (sites placed by the search and your proposed P routers) as low as possible, even if the route needs more hops. |
| **Minimum infrastructure cost** | A planning proxy based on installations and mast heights. |
| **Maximum reliability** | Independent paths, then RF quality among equally redundant options. It can favor extra routers. |

The number of candidate sites follows the route length, and so does the
search time. There is no fixed limit. Candidate sites are dense within half the
route length of the A–B line, at least 5 km and at most the corridor
half-width. Between that band and the corridor half-width, only the highest
point of each 4 km square is kept, so a short route can still use a dominant
summit some distance away. With the default 15 km corridor, a 5 km route gets
about 300 candidate sites and a 50 km route about 2,000.

**Search effort** sets how densely candidate sites are placed near the route:
**Quick · fewer candidate sites** keeps 2 per 2 km square, **Balanced ·
standard density** (the default) keeps 3, and **Thorough · densest, slowest**
keeps 6. Doubling the density roughly quadruples the search time, so Thorough
can take a few minutes on routes over 100 km. At every level the search
checks every plausible link between candidate sites, not only nearby ones, so
long hops between distant hilltops are found. It also places extra candidates
around A and B, where the first and last hops are usually hardest. The
Analysis diagnostics report how many candidate sites were generated.

The search then returns the route with the strongest weakest hop for each
router count. A route with more routers is listed only when it is stronger than
every route with fewer. Hops with clear line of sight and Fresnel clearance are
preferred over obstructed hops that rely on diffraction. Each planned hop is
checked again at the final terrain sample step before it is accepted. Finally,
each generated router is moved within the refinement radius when a nearby
position makes its hops stronger. The Analysis diagnostics say how many links
were screened and how many routers were moved.

**Required** routers are via points: the route passes through every required
router, in the order that gives the strongest route, and never uses a site
twice. Smaller searches can miss stronger alternatives. **Help: search effort**
summarizes the trade-off. **Only suggest sites near roads** adds the optional
[road filter](#road-filter).

| Search limit | Default and scope |
| --- | --- |
| **Maximum new routers** | 6 sites placed by the search. Existing MeshCore routers, proposed P routers and required routers use none of this budget. Set it to 0 to use only sites already in the plan. |
| **Maximum hops** | 7 links per endpoint-to-endpoint path, including backup paths. A direct route uses 1 hop and each intermediate router adds 1 hop. |

When routes have the same clearance class and their weakest links fall in the
same 1 dB margin band, **Fewest hops** can prefer the route that needs
fewer new sites.

Open **Advanced search limits** to adjust the search area, candidate grid or
final terrain sampling.

| Control | Default and effect |
| --- | --- |
| **Corridor half-width · m (each side and around endpoints)** | 15,000 m. The 30 km wide, square-ended band extends 15 km past A and B. It is the outer limit for generated candidates and guides route terrain downloads and the nearby MeshCore lookup. Candidates are dense only within half the route length of the line (at least 5 km). |
| **Candidate grid spacing · m** | 1,000 m between candidate grid points. Smaller spacing explores more possible locations. |
| **Maximum hop length · m (blank = auto)** | 50,000 m. Clearing the value removes the explicit distance cap. |
| **Refinement radius · m** and **Refinement step · m** | After the route is found, each generated router may move up to 250 m to strengthen its hops. Positions are sampled every 50 m, or at the terrain resolution if that is coarser. Your own proposed and existing routers never move. |
| **Final terrain sample step · m** | The default and maximum are 10 m between samples on final route links. The earlier screening stages default to 200 m and 50 m. |

![Search step with route objective, effort and the enabled road filter controls](images/route-search.png)

![Advanced search settings for area, candidate grid, hop distance and final terrain sampling](images/route-search-advanced.png)

## Editing on the map

Use **Set A**, **Set B** or **Add router**, then click the map. The mode stays
visible in the toolbar while it expects a click. **Cancel** or Esc returns to
browsing. Right-click a position for **Set start (A) here**, **Set destination
(B) here**, **Add proposed router here** or **Copy coordinates**. Copied
coordinates use latitude, longitude to six decimals.

![Map toolbar with placement, fit, edit history and candidate controls](images/map-toolbar.png)

![Right-click menu with placement, handheld probe and coordinate actions](images/map-context-menu.png)

- Click a site or link, or press **Enter** or **Space** on its focused map
  marker or line. You can click a few pixels beside a link or in a gap in a
  dotted line. The popup and map details panel show the link readings and
  terrain profile, including the curvature-adjusted terrain and required
  Fresnel boundary. If a site has several links, choose one from the link
  list. **Show in analysis** opens the selected link or site in Analysis.
- Right-click or long-press a site, or focus it and press **Shift+F10**, to
  edit its name, antenna height, gain and terminal clutter. With P.2108 enabled,
  the engine estimates local loss from nearby trees and buildings. For proposed
  routers, you can also change search policy, enter new coordinates or remove
  the router.
  Right-click a link to choose which of its two sites to edit. **Esc** closes
  the popup and returns focus to the map object.
- **Shift+click** or **Ctrl/Cmd+click** toggles a site in the selection.
  **Shift+drag** replaces the selection with the sites inside the box and keeps
  the map at the same zoom. You can also turn on **Select sites** and tap
  markers, or focus a marker and press **Shift+Enter**. Selected sites have a
  dashed outline. Use **Clear** or **Esc** to clear the selection.
- Select two or more sites to edit their **Antenna height · m** on the map or
  at the top of **1 Route**. This includes mesh clients, which use shared
  client radio settings for antenna gain. For other sites, the selection also
  provides **Antenna gain · dBi**. Fields marked
  **Mixed** keep their individual values until you enter a value. **Apply
  changes** saves the fields you edited. The policy applies to existing
  routers. Changing the height or gain of a site found by search adds it as a
  proposed router in its place and keeps the new router selected.
- **Remove routers** removes the selected proposed and existing routers from the
  project. Endpoints and sites shown only in a search result stay on the map.
  One **Undo** reverses the entire bulk edit or removal.
- On a square search-found marker such as R3, use the same context-menu
  shortcuts and choose **Pin R3 as P1** (the menu shows the next proposed router
  number). Adjust its settings and select **Pin router** to add it to your plan.
  The proposed router replaces the search-found marker and takes its place in
  the selection if it was selected.
  To remove one search-found router, choose **Remove** in its popup or in
  **Route → Routers → Search-found routers**.
- Select at least one proposed or search-found router and another site, then
  choose **Optimize placement** on the map or in **1 Route**. Set **Move radius · m**
  and run the optimization. Endpoints, mesh clients and existing MeshCore
  routers stay fixed and can anchor links. **How links are chosen** explains
  which selected links count. The search uses links between selected sites in
  the current route or mesh, or pairs within the configured link range before
  a solution is available. It searches for a higher weakest-link margin within
  the radius, using the plan's terrain and road filter.
- In **Placement preview**, hollow circles mark proposed positions and the table
  shows the predicted margins before and after. **Apply** is available when
  the weakest link improves. The preview identifies the limiting link when
  the weakest margin stays unchanged. Applying adds moved search-found
  sites as proposed routers, marks the previous route stale and refreshes live
  coverage. One **Undo** restores the entire edit.
- Drag either endpoint or a proposed router to move it. Dragging a site on
  the primary route previews its adjacent hops. Dragging a search-found site
  pins it as a new **Required** proposed router. Its old route links disappear
  from the map during the drag and stay hidden after you drop it.
- To remove every search-found router on the map, select **Remove found routers**
  in the map toolbar and confirm the count and router labels. Pinning or removing
  a router marks the previous route stale. Use **Undo** to restore the router or
  run a new search to validate the changed plan. Removal applies to the current
  search result. A later search can find the same site again.
- Thin dotted links show usable connections (0 dB or higher) to proposed
  routers, including optional routers outside the certified route. These links
  update as you drag a marker and connect sites that are still on the map.
- With live or saved coverage visible, right-click a location and choose
  **Analyse links from here**. The temporary handheld probe shows the predicted
  margin and distance to each usable site. Select **Show profile** for an
  elevation profile. **Close** or **Esc** clears the probe. **Add proposed
  router** or **Add coverage target** saves the location to the project.
- **Fit all** frames the plan sites and current route. **Undo** and **Redo** step
  through recent plan edits. **Candidates** shows generated sites from the search.
  **Roads near repeaters** toggles the selected alternative's nearby road geometry
  when available.
- Scroll with a mouse wheel or trackpad to zoom around the pointer. You can
  also pinch on a touchscreen or use **+** and **−** on the map or keyboard
  to zoom one level at a time. In the layer control, choose **OpenStreetMap** or
  **Kartverket topo**, and other enabled maps. Regional layers display
  **(outside view)** when the map is outside their coverage. Your selected
  basemap stays in place as you pan. Toggle **Live coverage**, **Terrain coverage**, **Predicted mesh coverage** (a saved run),
  **Coverage analysis area**, **Coverage difference** or **Coverage targets** as
  needed. **Map legend** explains the route lines and marker shapes.

Each site has one marker, and its shape says what kind of site it is:

| Marker | Meaning |
| --- | --- |
| Green **A** and blue **B** circles | Endpoints |
| Brown hexagon with a name (**P1**) | A proposed router you placed |
| Brown square (**R1**, **R2**…) | A new site the search found |
| Round purple dot | A MeshCore router. Light purple means **Optional**, dark purple means **Required**, a small grey dot means **Excluded** |
| Purple pill with a name | A MeshCore router used by the route |
| Small dark pin badge | The router is **Required** in every route |
| Grey dashed marker | A site in a stale route |

Proposed routers keep the same brown tag in a certified route. An underline
marks proposed and MeshCore routers used by the route.

![MeshCore router edit form with radio settings and search policy](images/map-router-policy.png)

![Proposed router details popup with a link picker, margin, terrain profile and Analysis button](images/map-route-site.png)

![Map legend showing site markers, route links, proposed mesh links and probe links](images/map-legend.png)

![Temporary handheld probe with predicted links and margins](images/map-coverage-probe.png)

![Layers control expanded with five basemaps and five coverage overlays](images/map-layer-control.png)

## Running a search and managing jobs

Choose **Find repeater route**. If ground terrain is ready, the search starts
after checking the plan. The engine generates and screens candidates, searches
for routes, and validates selected links at the final sampling step. A required
site needs valid ground elevation. If terrain is missing, review the readiness
message and the [terrain options](#terrain).

The job card shows the phase, elapsed time and progress when available. While it
runs, the inputs for that calculation are locked. **Cancel optimization** stops
the search. Use **Stop and keep this route** once a certified result is available
to retain the best result found so far. Its independent-path count can fall
short of the goal and the result records that the search stopped early.
**Cancel terrain preparation** stops a route terrain job and preserves previously
installed terrain. **Reconnect to job** resumes status checks if the connection
drops. When offered, **View results** opens **Analysis**. Use **Dismiss** (×) to
close the finished notice. The status above **Find repeater route** shows the
full message when a search finishes.

![Active route search job with elapsed time and stop or cancel controls](images/route-search-job.png)

Edits to endpoints, radio, terrain, sites or search settings can make the route
stale. The **Analysis** badge and grey verdict mark the result as stale, and the
old link lines turn grey and dashed. Use **Undo** to return to the certified
inputs, or run **Find repeater route** again to validate the new inputs and
restore route export. Recalculate coverage for a changed route.

![Analysis marking the previous route stale after an input edit](images/route-stale.png)

![Previous route shown as dashed grey lines on the map after an endpoint edit](images/map-stale-route.png)

## Reading Analysis

Read the verdict and key figures first. The tiles show router count, primary path
length, weakest link and independent paths. Under **Route alternative**, choose
a different certified solution or open **Compare all … route alternatives** and
select a row. The engine returns feasible alternatives for exact router counts
within the search. Switching alternatives reuses evaluated results and updates
the map. **Show route on map** takes you to the current route.

![Analysis verdict, four key figures, route alternative and export links](images/analysis-verdict.png)

The comparison shows existing and proposed counts, primary length, weakest
margin across the network, weakest margin on the primary path, LOS-blocked hops
and achieved versus requested independent paths. Independent paths share no
intermediate router. A backup with a small margin can be the network bottleneck
even when the primary route has margin to spare. The default path target is two.
Passing endpoint alternatives below 5 dB are marked **marginal**. A passing
margin smaller than one tenth of a decibel reads **<0.1 dB headroom**.

![Comparison table showing exact router counts, lengths, margins and achieved path counts](images/analysis-alternatives.png)

In **Links**, select a row or use the link picker above the chart. The table shows
**Distance**, **Weakest margin**, **Fresnel**, **LOS** and **Result**. The chart
shows ground with curvature, the surface when available, line of sight and the
required Fresnel boundary. Read the profile summary for the limiting points.
Expand **Forward and reverse link budget** for directional power, path loss,
received level, sensitivity and usable margin. **Detailed radio budget and
assumptions** shows the individual terms and model settings.

![Selected route's links with distance, usable margin, Fresnel clearance, LOS and validation](images/analysis-links.png)

![Terrain profile for one selected hop with chart legend and forward and reverse budgets](images/analysis-terrain-profile.png)

## Route exports

Use **CSV ↓**, **GeoJSON ↓** or **HTML report ↓** in **Analysis** to export the
selected certified route. CSV provides tabular results and GeoJSON provides map
features. Open the downloaded HTML file directly in a browser, even offline.
It contains an interactive map of the route, nearby roads when available, site
details and terrain profiles. Expand **Directional link budget** below a chart
to see the budget for that hop. Printing includes the budgets automatically.
Route exports include the diffraction model for each hop and the model
correction, terminal clutter and terrain sampling allowance in each direction.
They also record the ground data and the clutter source the route used: CSV in
the `ground_data` and `clutter_source` columns, GeoJSON in a top-level
`propagation` object, and the HTML report under **Planning assumptions**.

![Route export links for CSV, GeoJSON and the HTML report](images/route-exports.png)

The report includes a snapshot of the live coverage layer when it is visible
and at least one source has finished calculating. The legend shows how many
sources were included. Wait for the enabled sources to finish before exporting
to capture them all. The report also includes the latest completed saved run
when it matches the route, terrain and settings and has no unresolved or
unevaluated cells. Saved coverage counts use the full grid. Use **Map layer**
in the report to switch between the available coverage previews or hide them.
For a specific saved run or historical coverage, use
[coverage exports](#coverage-exports-and-reports).

## Coverage

Coverage is live. As soon as an endpoint or router is on the map, its handheld
coverage is drawn around it. There is no separate calculation step and no
certified route is needed. Each site gets its own coverage map, and the map shows
the strongest usable margin from any of them. **Help: live coverage** in
**2 Coverage** summarises the model. These are predictions from terrain and the
radio settings, not measurements.

![Live coverage from the endpoints and route routers with the colour scale legend](images/live-coverage-map.png)

### Moving sites

Drag an endpoint, a proposed router or a route repeater and its coverage follows
the marker: a coarse preview is recalculated while you drag, and a detailed map
replaces it when you let go. Editing coordinates, antenna heights, router
policies or radio settings in the sidebar recalculates the affected sites the
same way. Other sites keep their maps, so only the site you changed is redrawn.

The live model uses calibrated Delta-Bullington diffraction over ground
terrain, whatever engine route search uses. It includes free-space loss, Earth
curvature, the model correction for the terrain, terminal clutter at the site
where surface terrain exists, and a sampling allowance for the selected detail
level. If you choose **Deygout 3-edge** yourself, the live status reports the
fallback to Delta-Bullington. In **Strict LOS** validation mode, places
without line of sight are shown as uncovered. Fresnel clearance is evaluated
for route links.

### Which sites are shown

**2 Coverage** lists every site with coverage on the map, with the share of its
radius that is covered. Clear a site's checkbox to hide its coverage without
changing the plan. **Show live coverage on the map** turns the whole layer off;
the **Live coverage** entry in the map layers control does the same.

In **Sources & range**, **Show coverage for** chooses the kinds of site:

- **Endpoints A and B**, using the endpoint antenna heights from **Radio**.
- **Proposed routers** that you placed.
- **Routers in the selected route**. These follow the selected alternative and
  are hidden while the route is stale.
- **Existing routers included in the search** (policy **Optional** or
  **Required**). Excluded routers have no coverage.

All four are on by default. Sites at the same position are shown once.

### Range, detail and handheld

- **Coverage view** chooses **Two-way margin** (both directions must work, the
  default), **Router → handheld** or **Handheld → router**.
- **Radius · km** limits how far from each site coverage is calculated
  (1–80 km, default 20 km).
- **Detail** sets the map resolution: **Fine · 15 m**, **Standard · 30 m**
  (default) or **Coarse · 60 m**. Finer detail and larger radii take longer.
- **Handheld** sets the client radio: **Height AGL · m**, **Transmit power ·
  dBm**, **Antenna gain · dBi**, **Feed loss · dB**, **Sensitivity · dBm** and
  **Other losses · dB**. The example client uses 1.5 m AGL, 20 dBm, 2.15 dBi,
  −130 dBm sensitivity and no losses. It is separate from the route's radio
  assumptions.

![Handheld assumptions panel with client antenna height, power, gain, losses and sensitivity](images/coverage-handheld.png)

Display choices and range settings are remembered by your browser. Handheld
assumptions are saved with the project.

### Reading the map

Colour shows the best usable margin, after the fade margin, from any visible
site. Areas below 0 dB are left clear so the basemap shows through, and the
weakest few dB fade in so the edge of coverage stays readable. The **Live
coverage** legend on the map shows the colour scale in dB, the view and handheld
height, and how many sites are shown. Use **Hide** to collapse it.

- **Colour map** (in the legend and in **Display**) offers **Viridis** (default),
  **Plasma**, **Turbo (rainbow)**, **Cividis (colour-blind safe)**, **Magma** and
  **Margin bands (orange → green)**, which uses the shared 0, 5 and 10 dB bands.
- **Colour scale top · dB** sets the margin that gets the top colour (20, 30,
  40 or 60 dB).
- **Highlight where coverage overlaps** paints places reached by two or more
  sites in a single **Overlap colour** (pink by default), with a darker shade for
  three or more. The legend names both shades.
- **Hatch areas without terrain data** marks places where no terrain is
  installed. Turn it off to leave them clear.
- **Opacity** in the legend fades the whole layer.

Hover over the map to see which sites reach that point and their margins, for
example "2 sites overlap · R1 · 12.3 dB · A · 4.1 dB".

![Overlap highlighting where two routers both reach the handheld](images/live-coverage-overlap.png)

### Terrain for coverage

Coverage uses route terrain first, then supplemental coverage terrain. If a
project has no terrain yet, **2 Coverage** says so and **Open terrain setup**
takes you to **Terrain** in **1 Route**. When part of a site's radius has no
terrain, the site list reports the share. Choose **Prepare terrain for coverage
area** in **Sources & range** and review the estimate. Choose **Use cached
terrain tiles** when the cache already holds every tile, or **Download terrain**
to fetch the remaining tiles. The supplemental terrain covers every
shown site's radius. Use **Cancel terrain preparation** or **Reconnect to
terrain preparation** as needed. Coverage updates by itself when the tiles are
ready.

![Supplemental coverage terrain estimate with missing area, tile count, disk size and source list](images/coverage-terrain-download.png)

A coverage download preserves the certified route and its original terrain.
Supplemental tiles stay installed when sites or the route alternative change.
Clearing, uploading or preparing route terrain resets the supplemental set.
No-data pixels in the source data still show as hatched.

**Recalculate coverage** in the action bar discards the cached coverage maps and
calculates every site again.

### Saved runs

Failure scenarios, targets, exact-point inspection and coverage reports work on
saved runs: fixed-grid snapshots of a certified route. Open **Saved runs** in
**2 Coverage**. If it asks for a route, **Open route setup** takes you back to
the prerequisite.

Open **Saved run area, sources and calculation** to set up a run:

- **Area** is **Around the selected route** (the route search corridor plus the
  mesh buffer), **Area visible on the map**, or **Draw a custom boundary**
  (use **Draw area on map**, click at least three vertices and choose **Finish
  polygon**; Esc or **Cancel** leaves drawing and **Clear drawn area** removes
  the boundary).
- **Advanced sampling and limits** sets **Cell spacing · m** (default 1,000 m),
  **Mesh buffer · m** (default 5,000 m), **Profile step · m** (default 200 m) and
  **Maximum profile samples** (default 4,096). A profile over the sample cap
  stays unresolved.
- **Router sources** chooses which routers to use. Mesh clients in the
  certified mesh are always included. In A/B mode, **Include endpoints as
  sources** adds both endpoints, including on a direct route without repeaters.
- **Calculate saved run** shows the work estimate (a 4,096-cell budget by
  default, with hard limits of 16,384 cells, 64 sources and 250,000 cell/source
  evaluations). Confirm to start. **Cancel coverage** stops the job and can keep
  partial cells. **Reconnect to coverage run** resumes after a lost connection.
- **Quick approximate preview** evaluates at most 256 cells and cannot be saved.

![Custom saved-run boundary drawn on the map with the area controls open](images/coverage-drawn-area.png)

![Full coverage estimate with grid spacing, cell count, source evaluations and terrain availability](images/coverage-calculation-estimate.png)

**Analysis context** identifies the selected mesh and client assumptions. Select
a **Saved coverage run** for inspection, targets and exports. **Show saved run on
map** loads its cells without new RF work and hides the live layer while it is
shown; turn **Live coverage** back on to return. **Saved run view** chooses how
a saved run is drawn (two-way, either direction, overlapping routers or best
serving router). The run label includes the time, grid, height overrides and
state. An identical completed run is reused when route, terrain, sources, grid,
radio and model match. A stored result is limited to 100 MiB.

![Runs panel identifying the selected saved grid and its analysis context](images/coverage-runs.png)


## Location inspection

For a saved run, select it in **Saved runs** and choose **Show saved run on map** first.
Choose **Inspect a map location**, then click the location or press Enter to
inspect the map centre. You can inspect with the current route and coverage
settings before saving a run. The exact
point is evaluated using the relevant client assumptions and source heights.
A grid cell nearby represents a different sample.

Mesh clients can serve the inspected location even when the mesh has no
routers. On a direct A/B route, choose **Include endpoints as sources** when
prompted in **Saved runs**, then start inspection.

**Analysis** opens the inspection result. Read the best source, distance,
directional margins, two-way status and mesh component. The summary and details
use the same site labels as the map. The details list the other candidate links
and their rejection reasons. Open **Profile legend** to interpret the terrain
and Fresnel chart. The result states when the location is
outside the requested area, terrain is missing or the sample limit prevented an
evaluation. **Show location on map** returns to the marker. **Stop inspecting
locations** or **Cancel** exits inspection mode.

![Exact-point inspection showing directional margins, terrain profile and other router paths](images/coverage-location-inspection.png)

## Scenarios and targets

Use **3 Scenarios** to ask what changes on a calculated network. Saved runs are
snapshots. **Open saved runs** takes you to **2 Coverage** → **Saved runs** if a run is needed.

### Router failure

Open **Router failure scenario**. In **2 Coverage** → **Saved runs**, select a
completed, current run with a repeater source. Back in **3 Scenarios**, pick a
**Reference router**, check one or more **Disable …** boxes and choose
**Analyze failures**. The result reports surviving components and cells that
lost local access or a connection to the reference. A handheld can still
reach a surviving router in a disconnected component. Keep the reference
enabled to measure connectivity to that router. The boxes stay checked after
analysis for the selected run. **Reset scenario** clears the failure selection.
Analyze again to see the baseline.

![Router failure analysis showing lost local and reference-connected coverage](images/scenario-router-failure.png)

### Antenna heights and run comparison

Open **Antenna heights & run comparison**. Enter trial heights for the selected
route's repeater sources or choose **Set all to 3 m**, **Set all to 6 m** or
**Set all to 10 m**. Height scenarios accept 0.1–500 m AGL. Change at least one
height, then choose **Calculate height scenario** and approve the coverage
estimate. The run is saved separately. Affected certified backbone links are
revalidated at the trial heights. The scenario uses the existing mesh graph.

![Antenna-height fields for the selected repeater sources and the three presets](images/scenario-height-controls.png)

![Coverage confirmation for a height scenario that revalidates affected backbone links](images/scenario-height-estimate.png)

Use **Baseline run**, **Scenario run** and a shared **Reference router**.
The dashboard explains incompatible selections. Compare completed runs using
compatible project, terrain, model, radio, client and grid assumptions. Choose
**Compare runs on map** to see **Coverage difference** for reference-connected
coverage. The summary also reports local gains and losses, retained coverage,
unknown cells and unresolved profiles. The map legend labels both displayed
layers and its **Opacity** slider adjusts them together. Use the map layers
control to show either layer on its own.

**Apply heights to plan · undo available** saves the trial heights as plan edits.
Edited proposed sites become **Required**. Run a new route search and calculate
coverage again after applying. Use **Undo** if needed.

![Compatible baseline and height scenario showing gains, losses and shared assumptions](images/scenario-heights-comparison.png)

### Point, area and road targets

Open **Assess places, areas & roads**. Use **Place a point target on map**,
click the location, enter a name in **Name point target** and choose **Add
target**. Or expand **Add a point by coordinates** and enter **Latitude**,
**Longitude** and **Target name**, then select **Add target at coordinates**.

![Point target naming dialog with the Add target action](images/scenario-target-name.png)

Use **＋ Import GeoJSON targets** for a WGS84 GeoJSON FeatureCollection of
points, lines and polygons, up to 5 MiB. Use longitude, latitude order. Imported
features can include a name, minimum margin and a reference router ID in
`properties`. The fields are `name`, `minimum_margin_db` and `reference_id`.
The default minimum margin is 0 dB. Set **Road sample spacing · m** for
imported lines. It defaults to 100 m and accepts 25–5,000 m.

In the list, use **Focus** to locate a target or **Remove** to delete it.
Point targets also offer **Edit**. Change **Name** or **Minimum margin · dB**
(−100 to 100 dB) and choose **Save target** or **Cancel**. An edit clears old
assessments for the changed target set.

Select a completed, current run in **Saved runs**, then choose **Assess targets
against selected run**. Points and roads use exact-position path calculations.
Areas use conservative saved-grid evaluation. An unknown, out-of-area or
unresolved sample cannot establish a pass, and areas with too few representative
cells can need finer sampling. Use **Focus target** to see an assessed target.

![Named point target and the saved-run assessment showing a pass](images/scenario-targets.png)

To compare target outcomes, assess the same targets on two compatible saved
runs. Open **Compare target outcomes across runs**, choose a **Baseline target
report** and **Scenario target report**, then choose **Compare target reports**.
Each row shows the change and the two outcomes.

![Target report comparison showing the checkpoint outcome in each saved run](images/scenario-target-comparison.png)

## Coverage exports and reports

In **2 Coverage** → **Saved runs**, select the **Saved coverage run** and open
**Export & print report**. The selected run is used even if a different run
is displayed on the map. Review the export context before downloading.

- **Download GeoJSON cells & targets** includes spatial cell and target
  geometry for mapping.
- **Download JSON results** includes the saved grid and run metadata.
- **Download printable HTML report** includes an offline SVG map and the
  run's RF, terrain and grid assumptions. Open the downloaded file in a
  browser to print it.
- **Optional saved target report** can include assessed targets. **Optional
  comparison run** and **Reference router for comparison** add a compatible
  comparison to JSON and HTML reports.
- **Allow partial/cancelled results** and **Allow stale historical results**
  are separate opt-ins. A completed run with unresolved or unevaluated cells
  also requires the partial opt-in. Enable the relevant permissions and
  review the markings in the exported file.

![Coverage export panel with stale and partial opt-ins, report options and the three formats](images/coverage-export-options.png)

## Terrain and coordinates

The map and coordinate fields use WGS84. Input fields take latitude followed
by longitude. GeoJSON takes longitude followed by latitude. RF distances,
profiles and grids are calculated in the terrain's projected coordinate
reference system (CRS). Upload georeferenced GeoTIFF tiles that use the same
supported projected CRS and metre units.

- **DTM** normally represents bare earth. It is the default diffraction surface.
  The model places an antenna at ground elevation plus its configured height
  and uses ground terrain to score candidate sites.
- **DOM** is surface elevation and can include trees and buildings. Where
  available, the model subtracts DTM from DOM within 30 m of a site to estimate
  terminal clutter. DOM supplies diffraction obstacles only when you choose
  **Surface with trees and buildings (DOM)**.
- Some global elevation models, such as Copernicus GLO-30, are surface models
  offered as ground. Route search treats them as **surface model terrain**:
  it uses Delta-Bullington and a larger model correction, because trees and
  buildings are already part of the ground.
- A missing or masked ground sample is unknown. It cannot certify a link or
  coverage cell. A raster's outline shows its footprint. It can contain
  no-data gaps.

The **Terrain coverage** layer shows loaded ground and surface outlines and
highlights sampled gaps. The planner splits downloads into tiles, reprojects
source elevations to the project's projected CRS, and validates the tiles
before activating them. New projects use a compatible provider CRS where
available, otherwise a local WGS84 UTM zone or polar projection. The requested
route resolution accepts 1–1,000 m. The source resolution can set a coarser
effective limit. Supplemental coverage downloads start at 25 m and can
coarsen to the pixel budget. Basemaps and online terrain downloads require a
network connection. Uploaded terrain and RF calculation work locally.

To try the workflow with synthetic terrain, upload the [two-ridges GeoTIFF](../examples/synthetic_two_ridges.tif)
as ground terrain in a new project. Set **Start point** to **60.344700, 10.499586**
and **Destination** to **60.344700, 10.654851**. Under **Advanced search limits**,
set the corridor half-width to 1,200 m, candidate spacing to 250 m and maximum
hop length to 5,500 m. Choose **Quick · fewer candidate sites**, then
**Find repeater route**. The elevations in this sample are synthetic. They are
for practicing the workflow.

## Data sources

Open **⋯ → Data sources…** to manage the registry for all projects on the
server. Built-in terrain providers include Kartverket NHM (1 m ground and
surface elevation in mainland Norway), USGS 3DEP (10 m ground elevation in
covered areas of the United States), and Copernicus GLO-30 and GLO-90 (30 m and
90 m worldwide surface models). Built-in maps include OpenStreetMap,
OpenTopoMap, Esri Dark Gray (a dark map that makes the coverage heatmap
stand out), Kartverket topo and grey, and Sentinel-2 cloudless imagery.

Automatic selection works tile by tile. It prefers sources that cover the
tile centre, then finer native resolution, then higher priority. Other
eligible providers can fill missing pixels. Ground and surface downloads
select sources independently. Copernicus surface models can include trees
and buildings even when used for the ground input. Antenna elevations and
clearance predictions can differ from results calculated with bare-earth
elevation, especially in forests and built-up areas.

Use **Add source** for a WCS service, a single cloud-optimized GeoTIFF (COG),
a tiled COG collection, local GeoTIFF files, XYZ/WMTS map tiles, or a WMS map.
Use **Test** on an
enabled terrain provider to check a small area around the map centre. Use
**Preview** on a map layer to display it briefly. You can disable built-in
sources and edit or remove custom ones. A plan that pins a disabled or removed
source needs a new selection before estimating terrain again.

To use your own surface model, open **Add source** and select **Local GeoTIFF
files** or **WCS**. Enable **Surface (DOM)** and give the source a name,
attribution, native resolution and coverage. For WCS, enter the endpoint and
the surface coverage name. For local files, save the source to enable **Add
GeoTIFF files…**. You can select multiple files of up to 512 MiB each. Files
can use a supported geographic or projected CRS. The planner resamples them
to each project's grid. **Use bounds of the files** fills in the coverage
bounding box. Save the source to apply that box, then select it under
**Route → Terrain → Clutter source (DOM)**.

Each local product uses a directory under `local-sources/` next to
`providers.json`. You can also copy GeoTIFFs directly into that directory on
the server. **Remove** deletes a file from the shared source. Data already
prepared for a project remains in that project's terrain.

The registry stores custom definitions in `providers.json` under the server's
data directory. Set `RF_PLANNER_PROVIDERS_FILE` to use another path. The version
1 file contains `disabled_builtins` (built-in IDs to disable), `terrain` and
`basemaps`. Each custom definition has a unique lowercase ID, name, kind and
attribution. Terrain definitions also specify coverage, native resolution and
one or both elevation products (`dtm` and `dom`). Coverage can be global, a
bounding box, multiple boxes or polygon rings in WGS84. Coordinates in boxes
are west, south, east, north. An optional `region` (for example `"Norway"`)
labels the coverage in the source list instead of its bounds. Match each
product's fields to its source kind.
See the [provider schema](design/DATA_SOURCES.md#provider-definition-file).

This example defines a regional WCS and a tiled COG collection. Replace the
example URLs, coverage and attribution with values from your providers.

```json
{
  "version": 1,
  "disabled_builtins": [],
  "terrain": [
    {
      "id": "regional-wcs",
      "name": "Regional ground model",
      "kind": "wcs",
      "coverage": {"type": "bbox", "bbox": [10, 59, 12, 61]},
      "resolution_m": 2,
      "attribution": "Example mapping agency",
      "products": {
        "dtm": {
          "endpoint": "https://elevation.example.org/wcs",
          "coverage": "ground",
          "version": "1.0.0",
          "native_crs": ["EPSG:25833"],
          "format": "GeoTIFF"
        }
      }
    },
    {
      "id": "regional-cog-tiles",
      "name": "Regional elevation tiles",
      "kind": "cog_tiles",
      "coverage": {"type": "bbox", "bbox": [10, 59, 12, 61]},
      "resolution_m": 10,
      "attribution": "Example elevation programme",
      "products": {
        "dtm": {
          "url_template": "https://tiles.example.org/dem/{NS}{lat2}{EW}{lon3}.tif",
          "tile_degrees": 1.0
        }
      }
    }
  ],
  "basemaps": []
}
```

Keep each provider's attribution with the data and check its licence before
sharing maps, elevations or derived products. The map displays attribution for
active layers. Terrain estimates list the planned sources and their credits.
Browser map requests go directly to the map provider. For terrain services
that require HTTP headers, use server environment references such as
`${TERRAIN_API_TOKEN}`. The editor displays stored literal values as `***`.

## Road filter

In **Search**, check **Only suggest sites near roads**. **Max distance to
road (m)** defaults to 1,000 m and accepts 10–20,000 m. **Road classes**
offers **Public roads** for mapped road classes from motorways through
residential and service roads, or **Public roads and tracks** to also include
mapped tracks. The latter is the default class selection. Distances are
straight-line distances to mapped geometry. The filter applies to generated
sites. Endpoints, existing repeaters and manually pinned sites can still
participate beyond it.

RepeaterNet fetches OpenStreetMap data from Overpass in 0.1° latitude by
0.2° longitude tiles, about 11 × 11 km at 60° N. It requests tiles within
reach of valid candidate points and can reuse the same tiles across projects
on the server. **Loading road network** shows progress. **Analysis** reports
how many candidate grid points passed the filter.

**Roads near repeaters** appears when the selected alternative has nearby road
geometry and is on by default. Switching alternatives updates the geometry.
A route-site popup reports **Nearest road** in metres if known. The map looks
up to 1.5 times the configured road distance around selected repeaters,
including fixed sites. Mapped proximity gives no assurance about legal access
or the terrain between the road and the site. Road data is available under the
Open Database License (ODbL). [© OpenStreetMap contributors](https://www.openstreetmap.org/copyright).

## Keyboard shortcuts

| Key | Action |
| --- | --- |
| Tab / Shift+Tab | Move forward or backward between controls. |
| Enter / Space | Activate a focused button, disclosure, route alternative or link row as appropriate. |
| Shift+Enter | Toggle a focused map site in the selection. |
| Left / Right arrow, Home / End | Switch between the desktop **Map** and **Analysis** tabs when the tab strip has focus. |
| Esc | Clear selected map sites, close a dialog, project menu or map popup, or exit a map placement, drawing or inspection mode. |
| Ctrl+Z / Cmd+Z | Undo a plan edit. |
| Ctrl+Shift+Z / Cmd+Shift+Z, or Ctrl+Y | Redo a plan edit. |

Plan shortcuts are inactive while a text field, select or dialog owns focus.
The map's **Undo** and **Redo** buttons use the same current-project history.
This history is separate from **Recover previous save**.

## Mobile layout

On phones, the destination bar switches between **Setup**, **Map** and
**Analysis**. Within **Setup**, switch directly between **1 Route**,
**2 Coverage** and **3 Scenarios**. Choose **Map** to place sites or review
layers and **Analysis** to read the result. Placement and inspection actions
can switch destinations for you. The project bar shows whether changes are saved.

On short landscape touch screens, the destination bar sits to the left of the
workspace. Selected sites and the placement preview open beside the map,
where you can scroll through the before-and-after margins and apply or discard
the preview. In portrait, the selection panel opens below the map.

| Setup | Map | Analysis |
| --- | --- | --- |
| ![Mobile Setup showing the route steps and search action](images/mobile-setup.png) | ![Mobile Map showing the certified route and destination navigation](images/mobile-map.png) | ![Mobile Analysis showing the verdict and route figures](images/mobile-analysis.png) |

## Interpreting RF results

Route search and saved coverage combine free-space loss, antenna gains and feed
losses, Earth curvature, Fresnel clearance, terrain diffraction and receiver
sensitivity. By default route search uses Deygout over bare-earth terrain and
Delta-Bullington over surface models; coverage always uses Delta-Bullington.
The model correction accounts for measured optimism in the link budget. The
terminal clutter correction estimates the effect of nearby buildings or trees
using the difference between the surface and ground elevations around a site.
Below the key figures, **Analysis** names the engine, the ground data, the
clutter source and the model correction the result used. The directional
budgets show the diffraction model, model correction, terminal clutter and
sampling allowance for both directions. Saved coverage applies a sampling
allowance for profiles sampled more coarsely than the native terrain. Both
directions must pass to certify a hop.

~~~text
FSPL = 32.44 + 20 log10(distance_km) + 20 log10(frequency_MHz)
received power = TX power + TX gain - TX feed loss
                 - FSPL - diffraction - clutter
                 - model correction - terminal clutter - terrain sampling allowance
                 + RX gain - RX feed loss - miscellaneous loss
usable margin = received power - receiver sensitivity - required fade margin
~~~

**Pass** means the link meets **Link validation** in both directions. A
geometrically obstructed link can pass **RF propagation + diffraction** if
its budget still closes. **Strict line of sight + Fresnel** also requires clear
line of sight and the configured Fresnel zone clearance. The first Fresnel
zone is the region around the direct radio path where obstacles affect the
signal. The Earth k-factor scales the radius used to calculate curvature.
The default uses the mean Earth radius.

| Usable margin | Interpretation |
| --- | --- |
| ≥ 10 dB | Strong, green. |
| 5 to < 10 dB | Good, light green. |
| 0 to < 5 dB | Marginal, amber. |
| < 0 dB, or a failed validation check | Fails, red and dashed on the route map. |
| Previous inputs | Stale, grey and dashed on the route map. |

Use the numbers and the validation result with the map colors. Compare the
weakest direction on each hop, the weakest hop across the whole network and
the independent-path count. Margin bands describe the modeled reserve after
the configured fade margin. At an unmeasured site, signal strength often differs
from the budget by about ±15.0 dB in the calibration. The configured fade
margin is a reserve for changes over time, where the calibration found a
typical standard deviation of about 3 dB. Analysis shows the prediction
spread separately, since site uncertainty depends on factors such as local
obstacles and antenna placement.

## Limitations

- Endpoint and mesh searches are bounded and can use heuristics, so connection
  quality depends on the area, candidate spacing,
  equipment assumptions and search limits. It cannot establish global
  optimality across the landscape.
- Sampled profiles can miss obstacles between samples. Surface data may omit
  buildings, new growth or recent changes. The model does not represent full
  terrain and climate propagation or measure interference or packet delivery.
- **Minimum infrastructure cost** is a proxy for installations and mast
  heights. Access, ownership and actual construction costs require separate
  checks. Test predicted routes and marginal handheld locations in the field.

## Troubleshooting

| What you see | What to check |
| --- | --- |
| The server opens a sign-in form | Use the token supplied by your server operator in **Access token**. If it is rejected, verify the server address and token. |
| Project list looks different | Reopen the original browser profile on the same server address. Look in **Archived projects** if the project was archived. |
| Saving fails or a project switch is blocked | Correct highlighted fields, restore the connection and choose **Retry save** if shown. If the browser suggests nearby values, use one of those values before switching. |
| Terrain estimate or download fails | Check the coordinates, corridor width, resolution, server disk space and connectivity. Try a coarser estimate or add compatible local ground tiles. |
| A selected site has missing ground elevation | Check **Terrain coverage**. Extend the ground tiles or move the site to terrain with valid elevation. |
| MeshCore lookup fails or returns few routers | Check provider connectivity and corridor width. Refresh the feed, work with saved routers or add a proposed site manually. |
| The road-filtered search fails | Check Overpass connectivity and the error in the job card. You can turn off **Only suggest sites near roads** to search without the road constraint. |
| No certified route or too few independent paths | Review required or excluded sites, terrain, hop limit, antenna assumptions, corridor width and effort. Changing these settings starts a different search when you choose **Find repeater route** again. |
| Coverage has no selectable sources | For a direct route, enable **Include endpoints as sources**. After a route edit, certify the route and then recalculate coverage. |
| Coverage has unknown or unresolved samples | Review the terrain status. Download additional coverage terrain for gaps. For unresolved profiles, review **Profile step · m** and **Maximum profile samples**. |
| Selected run cannot be inspected | Load the run with **Show saved run on map** before using **Inspect a map location**. |
| A comparison or target assessment is disabled | Read the compatibility message and check the selected run. Comparisons need compatible runs and a shared reference. Assessment needs saved targets and a completed current run. |
| Export is unavailable | For a stale route, run a new search. For historical coverage, select the saved run and review the partial and stale export options. |
| Basemap is blank | Check the connection or try the other basemap. Local plan and result layers can still appear without basemap tiles. |
