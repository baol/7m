//! The map's files as this baker reads them: Overpass JSON with `out tags geom` (or `out geom`).
//! Its own reader; the ODbL Baker (`m7-osm`) has another and shares nothing with this crate.

/// So many units of position to a degree.
pub const UNIT: f64 = 1e7;

/// A position: latitude and longitude in 1e-7 degree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Point {
    pub lat: i32,
    pub lon: i32,
}

impl Point {
    /// Latitude and longitude [deg]: a whole number and 1e7 are both exact, so their
    /// quotient is the double nearest to the decimal, as a parser's is.
    pub fn latlon(self) -> [f64; 2] {
        [self.lat as f64 / UNIT, self.lon as f64 / UNIT]
    }
}

/// What an element is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Shape {
    Node,
    Way,
    /// An area of several ways (a lake with islands).
    Relation,
}

/// One line of an element: a way's points, a node's one, or a member of a relation with
/// its role there (`outer`, `inner`; empty otherwise).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Line {
    pub role: String,
    pub pts: Vec<Point>,
}

/// A line, an area or a point, with what its source says of it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Element {
    /// A water area of a wider region than the rest of its source's data.
    pub water: bool,
    pub shape: Shape,
    /// Its number in its source.
    pub id: u64,
    /// Its tags, by key.
    pub tags: Vec<(String, String)>,
    pub lines: Vec<Line>,
}

impl Element {
    pub fn tag(&self, k: &str) -> Option<&str> {
        self.tags.iter().find(|t| t.0 == k).map(|t| t.1.as_str())
    }
}

/// The point of a JSON object with `lat` and `lon`; None where it has none.
fn point(q: &serde_json::Value) -> Result<Option<Point>, String> {
    let (Some(lat), Some(lon)) = (q["lat"].as_f64(), q["lon"].as_f64()) else { return Ok(None) };
    let p = Point { lat: (lat * UNIT).round() as i32, lon: (lon * UNIT).round() as i32 };
    if p.latlon() != [lat, lon] {
        return Err(format!("position {lat}, {lon} is not in the map's steps of 1e-7 degree"));
    }
    Ok(Some(p))
}

/// The elements of one of the map's files, in its order: those with a line of two points or
/// more, and the nodes.
pub fn elements_of(v: &serde_json::Value, water: bool) -> Result<Vec<Element>, String> {
    let line = |g: &serde_json::Value, role: &str| -> Result<Option<Line>, String> {
        let mut pts = Vec::new();
        for q in g.as_array().map_or(&[][..], |g| g) {
            pts.extend(point(q)?);
        }
        Ok((pts.len() >= 2).then(|| Line { role: role.into(), pts }))
    };
    let mut out = Vec::new();
    for e in v["elements"].as_array().ok_or("no elements")? {
        let mut tags: Vec<(String, String)> = e["tags"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect()).unwrap_or_default();
        tags.sort();
        let (shape, lines) = match e["type"].as_str() {
            Some("node") => (Shape::Node, point(e)?.map(|p| Line { role: String::new(), pts: vec![p] }).into_iter().collect()),
            Some("way") => (Shape::Way, line(&e["geometry"], "")?.into_iter().collect()),
            Some("relation") => {
                let mut l = Vec::new();
                for m in e["members"].as_array().map_or(&[][..], |m| m).iter().filter(|m| m["type"] == "way") {
                    l.extend(line(&m["geometry"], m["role"].as_str().unwrap_or(""))?);
                }
                (Shape::Relation, l)
            }
            _ => continue,
        };
        let lines: Vec<Line> = lines;
        if let (Some(id), false) = (e["id"].as_u64(), lines.is_empty()) {
            out.push(Element { water, shape, id, tags, lines });
        }
    }
    Ok(out)
}
