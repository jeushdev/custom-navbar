//! The scenes that come with the dock look on the status bar, its panel and the widgets as they did before people could make
//! their own. After a change that should be seen, look at the pictures and put the new numbers here.
use dockcraft::canvas::Canvas;
use dockcraft::design::Theme;
use dockcraft::scene::SceneKind::{self, *};
use dockcraft::status_art as art;
use dockcraft::widget_art::{self, Load, Look, Mood, Sky, EDGE_HEIGHT, WEATHER_HEIGHT, WIDE};

fn hash(so_far: u64, canvas: &Canvas) -> u64 {
    canvas.pixels.iter().fold(so_far, |hash, pixel| (hash ^ *pixel as u64).wrapping_mul(0x100_0000_01b3))
}

fn all(scene: SceneKind) -> [u64; 2] {
    let theme = &Theme::from(scene);
    let (mut bar, mut widgets) = (1u64, 1u64);
    for (i, tick) in [0, 3, 7, 21, 47, 92].into_iter().enumerate() {
        let part = i as f64 / 5.0;
        let mut show = |width, height, draw: &dyn Fn(&mut Canvas)| {
            let mut canvas = Canvas::new(width, height);
            draw(&mut canvas);
            bar = hash(bar, &canvas);
        };
        show(18, 14, &|on| art::battery(on, theme, 0, 13, part, i % 2 == 0, tick));
        show(10, 14, &|on| art::glow(on, theme, 0, 12, part, tick));
        show(15, 14, &|on| art::signal(on, theme, 12, i as i32));
        show(14, 14, &|on| art::volume(on, theme, 11, i as i32 * 20, tick));
        show(70, 28, &|on| art::battery_scene(on, theme, part, false, part * 23.0, tick));
        show(14, 7, &|on| art::switch(on, theme, i % 2 == 0, 0x4C9AFF));
        show(70, 10, &|on| art::volume_slider(on, theme, part));
        show(90, 21, &|on| art::standing_edge(on, theme, i % 2 == 0));
        show(90, 13, &|on| art::hanging_edge(on, theme));

        let look = Look::new(scene, tick, part * 23.0);
        let skies = [None, Some(Sky::Clear), Some(Sky::Cloudy), Some(Sky::Rain), Some(Sky::Storm), Some(Sky::Snow)];
        let load = Load { processor: part, memory: part, turned: part };
        let mood = Mood { asleep: i == 2, looks: i as i32 % 3 - 1, hop: if i > 3 { 12 } else { 0 } };
        let mut show = |width, height, draw: &dyn Fn(&mut Canvas)| {
            let mut canvas = Canvas::new(width, height);
            draw(&mut canvas);
            widgets = hash(widgets, &canvas);
        };
        show(72, EDGE_HEIGHT, &|on| widget_art::edge(on, theme, None, i as i32, part));
        show(72, EDGE_HEIGHT, &|on| widget_art::edge(on, theme, Some(i), 0, 1.0));
        show(WIDE, 16, &|on| widget_art::music(on, &look, part, i != 0));
        show(WIDE, 32, &|on| widget_art::focus(on, &look, part, true));
        show(WIDE, 26, &|on| widget_art::buddy(on, &look, mood));
        show(WIDE, WEATHER_HEIGHT, &|on| widget_art::weather(on, &look, skies[i], i as i32 % 2 * 9));
        show(WIDE, 14, &|on| widget_art::habit(on, &look, &[1, 2, 3, 0, 5, 6, 7]));
        show(WIDE, 45, &|on| widget_art::calendar(on, &look, 3..16, Some(16), Some(20)));
        show(WIDE, 36 + i as i32 * 4, &|on| widget_art::note(on, &look));
        show(WIDE, 34, &|on| widget_art::this_pc(on, &look, load));
        show(WIDE, 26, &|on| widget_art::countdown(on, &look, part));
        show(WIDE, 34, &|on| widget_art::claude(on, &look, part));
    }
    [bar, widgets]
}

#[test]
fn the_scenes_that_come_with_the_dock_look_the_same() {
    assert_eq!(
        [Snow, Grass, CherryBlossom].map(all),
        [
            [9636442073678514112, 2685784317081670536],
            [3847010645719304127, 7891003726560331128],
            [5057711663862596470, 13382021181631283879]
        ]
    );
}
