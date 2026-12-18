use super::*;

fn mv(x: f64, y: f64) -> Action {
    Action::Move { x, y }
}

fn finish(r: Recorder) -> Recording {
    r.finish("id1".into(), "t".into(), 0).expect("recording")
}

#[test]
fn empty_recorder_yields_nothing() {
    assert!(Recorder::new().finish("a".into(), "b".into(), 0).is_none());
}

#[test]
fn identical_positions_are_dropped() {
    let mut r = Recorder::new();
    r.push(0, mv(10.0, 10.0));
    r.push(20, mv(10.0, 10.0));
    r.push(40, mv(11.0, 10.0));
    assert_eq!(finish(r).events.len(), 2);
}

#[test]
fn fast_moves_coalesce_but_keep_the_final_position() {
    let mut r = Recorder::new();
    r.push(100, mv(0.0, 0.0));
    r.push(101, mv(1.0, 0.0));
    r.push(102, mv(2.0, 0.0));
    r.push(103, mv(3.0, 0.0));
    let rec = finish(r);
    let last = rec.events.last().unwrap();
    assert_eq!(
        last.action,
        mv(3.0, 0.0),
        "the resting position must survive coalescing"
    );
    assert!(rec.events.len() < 4);
}

#[test]
fn pending_move_is_flushed_before_a_click() {
    let mut r = Recorder::new();
    r.push(0, mv(0.0, 0.0));
    r.push(1, mv(50.0, 50.0));
    r.push(2, Action::Down { b: Button::Left });
    r.push(40, Action::Up { b: Button::Left });
    let rec = finish(r);
    let down = rec
        .events
        .iter()
        .position(|e| matches!(e.action, Action::Down { .. }))
        .unwrap();
    assert_eq!(
        rec.events[down - 1].action,
        mv(50.0, 50.0),
        "cursor must arrive before the click"
    );
}

#[test]
fn held_buttons_are_released_at_the_end() {
    let mut r = Recorder::new();
    r.push(0, mv(0.0, 0.0));
    r.push(10, Action::Down { b: Button::Left });
    r.push(20, Action::Down { b: Button::Right });
    r.push(30, Action::Up { b: Button::Right });
    let rec = finish(r);
    let tail: Vec<_> = rec.events.iter().rev().take(1).collect();
    assert_eq!(tail[0].action, Action::Up { b: Button::Left });
    let mut tracker = ButtonTracker::default();
    for e in &rec.events {
        tracker.apply(&e.action);
    }
    assert!(
        tracker.release_all().is_empty(),
        "no button may remain pressed"
    );
}

#[test]
fn times_are_rebased_to_zero() {
    let mut r = Recorder::new();
    r.push(5_000, mv(0.0, 0.0));
    r.push(5_100, mv(9.0, 9.0));
    let rec = finish(r);
    assert_eq!(rec.events[0].t, 0);
    assert_eq!(rec.duration_ms, 100);
}

#[test]
fn long_head_pause_is_capped() {
    let mut r = Recorder::new();
    r.push(0, mv(0.0, 0.0)); // start position
    r.push(8_000, mv(5.0, 5.0)); // user waited 8s before moving
    r.push(8_500, mv(9.0, 9.0));
    let rec = finish(r);
    assert_eq!(rec.events[1].t, 300);
    assert_eq!(
        rec.events[2].t, 800,
        "relative timing after the pause is preserved"
    );
}

#[test]
fn json_shape_is_compact_and_stable() {
    let e = Event {
        t: 12,
        action: mv(1.5, 2.0),
    };
    assert_eq!(
        serde_json::to_string(&e).unwrap(),
        r#"{"t":12,"k":"move","x":1.5,"y":2.0}"#
    );
    let d = Event {
        t: 3,
        action: Action::Down { b: Button::Middle },
    };
    assert_eq!(
        serde_json::to_string(&d).unwrap(),
        r#"{"t":3,"k":"down","b":"middle"}"#
    );
    let back: Event = serde_json::from_str(r#"{"t":9,"k":"wheel","dx":0,"dy":-1}"#).unwrap();
    assert_eq!(back.action, Action::Wheel { dx: 0, dy: -1 });
}

#[test]
fn stats_count_distance_and_clicks() {
    let mut r = Recorder::new();
    r.push(0, mv(0.0, 0.0));
    r.push(10, mv(3.0, 4.0));
    r.push(20, Action::Down { b: Button::Left });
    r.push(30, Action::Up { b: Button::Left });
    r.push(40, Action::Wheel { dx: 0, dy: 1 });
    let s = finish(r).stats();
    assert_eq!((s.moves, s.clicks, s.wheels), (2, 1, 1));
    assert!((s.distance_px - 5.0).abs() < 1e-9);
}

#[test]
fn plan_scales_time_by_speed() {
    let mut r = Recorder::new();
    r.push(0, mv(0.0, 0.0));
    r.push(100, mv(5.0, 5.0));
    r.push(1_100, mv(9.0, 9.0));
    let rec = finish(r);
    assert_eq!(plan(&rec, 1.0)[2].at.as_millis(), 1_100);
    assert_eq!(plan(&rec, 2.0)[2].at.as_millis(), 550);
    assert_eq!(plan(&rec, 0.5)[2].at.as_millis(), 2_200);
    assert_eq!(scaled_duration(&rec, 2.0).as_millis(), 550);
    assert_eq!(clamp_speed(f64::NAN), 1.0);
    assert_eq!(clamp_speed(1_000.0), MAX_SPEED);
    assert_eq!(clamp_speed(0.0), MIN_SPEED);
}

#[test]
fn thumbnail_stays_inside_its_box_and_marks_clicks() {
    let mut r = Recorder::new();
    r.push(0, mv(100.0, 100.0));
    r.push(10, mv(1900.0, 100.0));
    r.push(20, Action::Down { b: Button::Left });
    r.push(30, Action::Up { b: Button::Left });
    r.push(40, mv(1900.0, 1000.0));
    let (thumb, clicks) = finish(r).thumbnail(THUMB_W, THUMB_H, 64);
    assert_eq!(clicks.len(), 1);
    for p in thumb.iter().chain(clicks.iter()) {
        assert!(
            p[0] >= 0.0 && p[0] <= THUMB_W && p[1] >= 0.0 && p[1] <= THUMB_H,
            "{p:?}"
        );
    }
}

fn temp_store() -> Store {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    Store::new(std::env::temp_dir().join(format!("trace-test-{}-{n}", std::process::id()))).unwrap()
}

fn sample(store: &Store, created: u64, name: &str) -> Recording {
    let mut r = Recorder::new();
    r.push(0, mv(0.0, 0.0));
    r.push(50, mv(20.0, 20.0));
    r.finish(store.new_id(created), name.into(), created)
        .unwrap()
}

#[test]
fn store_roundtrip_list_rename_delete() {
    let store = temp_store();
    let a = sample(&store, 1_000, "old");
    let b = sample(&store, 2_000, "new");
    store.save(&a).unwrap();
    store.save(&b).unwrap();

    assert_eq!(store.load(&a.id).unwrap(), a);
    let list = store.list().unwrap();
    assert_eq!(
        list.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        ["new", "old"]
    );
    assert_eq!(store.count(), 2);

    store.rename(&a.id, "  renamed  ").unwrap();
    assert_eq!(store.load(&a.id).unwrap().name, "renamed");
    assert!(store.rename(&a.id, "   ").is_err());

    store.delete(&a.id).unwrap();
    assert_eq!(store.count(), 1);
    let _ = std::fs::remove_dir_all(store.dir());
}

#[test]
fn store_rejects_path_traversal_ids() {
    let store = temp_store();
    for bad in ["../x", "..\\x", "a/b", "", "a.b", "x\0y"] {
        assert!(!valid_id(bad), "{bad:?}");
        assert!(store.load(bad).is_err());
        assert!(store.delete(bad).is_err());
    }
    let _ = std::fs::remove_dir_all(store.dir());
}

#[test]
fn new_ids_do_not_collide() {
    let store = temp_store();
    let a = sample(&store, 7, "a");
    store.save(&a).unwrap();
    let b = sample(&store, 7, "b");
    assert_ne!(a.id, b.id);
    let _ = std::fs::remove_dir_all(store.dir());
}

#[test]
fn corrupt_files_do_not_break_the_list() {
    let store = temp_store();
    store.save(&sample(&store, 1, "ok")).unwrap();
    std::fs::write(store.dir().join("junk.json"), b"{not json").unwrap();
    assert_eq!(store.list().unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(store.dir());
}
