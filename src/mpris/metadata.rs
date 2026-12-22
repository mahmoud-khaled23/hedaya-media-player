use std::collections::HashMap;

use zbus::zvariant::{ObjectPath, OwnedValue, Value};

use crate::models::Track;

pub fn track_object_path(track_id: i64) -> String {
    format!("/io/github/hedayaplayer/Hedaya/track/{track_id}")
}

pub fn metadata_for(track: Option<&Track>) -> HashMap<String, OwnedValue> {
    let mut map = HashMap::new();
    let Some(track) = track else {
        return map;
    };

    let path = track_object_path(track.id);
    if let Ok(object_path) = ObjectPath::try_from(path.as_str()) {
        insert(&mut map, "mpris:trackid", Value::from(object_path));
    }
    insert(&mut map, "xesam:title", Value::from(track.display_title()));
    insert(
        &mut map,
        "xesam:artist",
        Value::from(vec![track.display_artist().to_string()]),
    );
    insert(&mut map, "xesam:album", Value::from(track.display_album()));
    insert(
        &mut map,
        "mpris:length",
        Value::from((track.duration_ms as i64) * 1000),
    );
    if let Ok(url) = url::Url::from_file_path(&track.path) {
        insert(&mut map, "xesam:url", Value::from(url.to_string()));
    }
    if let Some(art) = &track.artwork_path {
        if let Ok(url) = url::Url::from_file_path(art) {
            insert(&mut map, "mpris:artUrl", Value::from(url.to_string()));
        }
    }
    map
}

fn insert(map: &mut HashMap<String, OwnedValue>, key: &str, value: Value<'_>) {
    if let Ok(owned) = OwnedValue::try_from(value) {
        map.insert(key.to_string(), owned);
    }
}
