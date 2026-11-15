//! Image identities come from the frozen input, including explicit logical-only scenes.
use crate::Result;
use serde_json::Value;
use std::collections::BTreeSet;

pub(super) fn validate<'a>(
    input: &Value,
    rows: &'a [Value],
    count: usize,
) -> Result<Vec<&'a Value>> {
    let mut expected = BTreeSet::new();
    let mut logical = BTreeSet::new();
    for scene in input["scenes"]
        .as_array()
        .ok_or("C04 input scenes missing")?
    {
        let name = scene["name"].as_str().ok_or("C04 scene name missing")?;
        if scene["image"] == false {
            logical.insert(name.to_owned());
        } else {
            for index in 0..scene["frames"]
                .as_array()
                .ok_or("C04 input frames missing")?
                .len()
            {
                expected.insert((
                    name.to_owned(),
                    index as u64,
                    format!("{name}/frame-{index}"),
                ));
            }
        }
    }
    if expected.len() != count {
        return Err("C04 profile frame count differs from frozen input".into());
    }
    let mut images = Vec::new();
    for row in rows {
        let name = row["scene"]
            .as_str()
            .ok_or("C04 comparison scene missing")?;
        if row["status"] == "NOT_APPLICABLE" {
            if !logical.remove(name) || row.get("path").is_some() || row.get("frame").is_some() {
                return Err("C04 unexpected logical-only image row".into());
            }
            continue;
        }
        let index = row["frame"].as_u64().ok_or("C04 frame index missing")?;
        let path = row["path"].as_str().ok_or("C04 frame path missing")?;
        if !expected.remove(&(name.to_owned(), index, path.to_owned())) {
            return Err("C04 duplicate or unexpected image frame".into());
        }
        images.push(row);
    }
    if !expected.is_empty() || !logical.is_empty() {
        return Err("C04 frame inventory incomplete".into());
    }
    Ok(images)
}
