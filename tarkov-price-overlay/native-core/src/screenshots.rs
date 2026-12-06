use std::io;
use std::path::Path;
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

use regex::Regex;
use serde::Serialize;

static SHOT_NAME: LazyLock<Regex> = LazyLock::new(|| {
    let number = r"-?[0-9]+(?:\.[0-9]+)?";
    Regex::new(&format!(r"^[0-9]{{4}}-[0-9]{{2}}-[0-9]{{2}}\[[0-9]{{1,2}}-[0-9]{{2}}\]_({number}), ({number}), ({number})_({number}), ({number}), ({number}), ({number})")).expect("valid screenshot pattern")
});

#[derive(Serialize)]
pub struct Pose {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub qx: f64,
    pub qy: f64,
    pub qz: f64,
    pub qw: f64,
}

#[derive(Serialize)]
pub struct Screenshot {
    ts: f64,
    name: String,
    #[serde(flatten)]
    pose: Pose,
}

pub fn parse(name: &str) -> Option<Pose> {
    let groups = SHOT_NAME.captures(name)?;
    let [x, y, z, qx, qy, qz, qw] = groups.extract().1;
    let pose = Pose { x: x.parse().ok()?, y: y.parse().ok()?, z: z.parse().ok()?, qx: qx.parse().ok()?, qy: qy.parse().ok()?, qz: qz.parse().ok()?, qw: qw.parse().ok()? };
    [pose.x, pose.y, pose.z, pose.qx, pose.qy, pose.qz, pose.qw].into_iter().all(f64::is_finite).then_some(pose)
}

pub fn latest(folder: &Path) -> io::Result<Option<Screenshot>> {
    let mut latest: Option<(SystemTime, Screenshot)> = None;
    for entry in folder.read_dir()? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let Some(extension) = Path::new(name).extension().and_then(|extension| extension.to_str()) else {
            continue;
        };
        if !["png", "jpg", "jpeg", "bmp"].iter().any(|suffix| extension.eq_ignore_ascii_case(suffix)) {
            continue;
        }
        let Some(pose) = parse(name) else {
            continue;
        };
        let Ok(modified) = entry.path().metadata().and_then(|metadata| metadata.modified()) else {
            continue;
        };
        if latest.as_ref().is_some_and(|(previous, _)| modified <= *previous) {
            continue;
        }
        let timestamp = modified.duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_secs_f64()).unwrap_or_else(|error| -error.duration().as_secs_f64());
        latest = Some((modified, Screenshot { ts: timestamp, name: name.to_owned(), pose }));
    }
    Ok(latest.map(|(_, shot)| shot))
}
