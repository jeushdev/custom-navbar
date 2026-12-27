//! Every frame must be the same as the one the C# dock draws. `check-scenes` made the list of those.
use dockcraft::scene::{DockEdge, Scene, SceneKind};

#[test]
fn draws_the_same_frames_as_the_csharp_dock() {
    let mut expected = include_str!("scenes.txt").lines();
    let mut compared = 0;
    for kind in [SceneKind::Snow, SceneKind::Grass, SceneKind::CherryBlossom] {
        for edge in [DockEdge::Bottom, DockEdge::Top, DockEdge::Left, DockEdge::Right] {
            for length in [90, 187, 240, 311] {
                let upright = matches!(edge, DockEdge::Left | DockEdge::Right);
                let (width, height) = if upright { (15, length) } else { (length, 15) };
                let mut scene = Scene::new(kind, edge, width, height);
                for step in 0..=160 {
                    let hash = scene
                        .draw((step as f64 / 60.0).min(1.0), step < 160, step % 3 != 1)
                        .iter()
                        .fold(0xcbf29ce484222325u64, |hash, pixel| (hash ^ *pixel as u64).wrapping_mul(0x100000001b3));
                    let line = format!(
                        "{kind:?} {edge:?} {length} {step} {}x{} {},{} {hash:016x}",
                        scene.width(),
                        scene.height(),
                        scene.dock_x,
                        scene.dock_y
                    );
                    assert_eq!(Some(line.as_str()), expected.next());
                    compared += 1;
                }
            }
        }
    }
    assert_eq!(None, expected.next());
    assert_eq!(compared, 3 * 4 * 4 * 161);
}
