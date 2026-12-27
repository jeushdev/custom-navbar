//! How the dock moves: off the screen and back, and pulled away from its place by the mouse as if on a rubber band.
//! It only calculates; the dock asks for the next position at each screen refresh.

const SHOW_TIME: f64 = 0.42;
const HIDE_TIME: f64 = 0.3;
// How hard the band pulls and how soon it stops swinging: while held, and after letting go.
const HELD: (f64, f64) = (400.0, 38.0);
const FREE: (f64, f64) = (260.0, 15.0);

type Point = (f64, f64);

pub struct Motion {
    away: Point,        // How far it goes to hide.
    hidden: f64,        // 0 is in place, 1 is off the screen.
    from: f64,          // Where the current slide started.
    slide: Option<f64>, // Seconds since then.
    shows: bool,
    anchor: Option<Point>, // Where the mouse took hold of it.
    reach: f64,            // Pulls less and less, the further the mouse goes compared to this.
    x: Axis,
    y: Axis,
}

/// The pull along one direction.
#[derive(Default)]
struct Axis {
    spring: f64, // Swings back to 0.
    speed: f64,
    pull: f64, // Pixels away from its place: where it is held, plus the spring.
    pull_speed: f64,
    held: f64, // Where it is held, evened out.
    held_speed: f64,
}

impl Motion {
    /// Starts hidden.
    pub fn new(scale: f64) -> Self {
        Motion {
            away: (0.0, 0.0),
            hidden: 1.0,
            from: 1.0,
            slide: None,
            shows: false,
            anchor: None,
            reach: 1100.0 * scale,
            x: Axis::default(),
            y: Axis::default(),
        }
    }

    pub fn is_moving(&self) -> bool {
        self.slide.is_some() || self.anchor.is_some() || self.x.is_swinging() || self.y.is_swinging()
    }

    /// Sets how far it goes to hide. If its place is new, the jump says how far it came from, and it springs across.
    pub fn set_place(&mut self, away: Point, jump: Point) {
        self.away = away;
        for (axis, jump) in [(&mut self.x, jump.0), (&mut self.y, jump.1)] {
            axis.spring += jump;
            axis.pull += jump;
        }
    }

    pub fn slide(&mut self, show: bool) {
        (self.shows, self.from, self.slide) = (show, self.hidden, Some(0.0));
    }

    /// Follows the mouse from this point, and less the further it gets. From wherever it is now, it springs to there.
    pub fn hold(&mut self, anchor: Point) {
        self.anchor = Some(anchor);
        for axis in [&mut self.x, &mut self.y] {
            (axis.held, axis.spring) = (0.0, axis.pull);
        }
    }

    /// Lets it spring back, starting at the speed it has.
    pub fn let_go(&mut self) {
        self.anchor = None;
        for axis in [&mut self.x, &mut self.y] {
            (axis.spring, axis.speed) = (axis.pull, axis.pull_speed);
            (axis.held, axis.held_speed) = (0.0, 0.0);
        }
    }

    /// Goes on for this long and returns how far the dock then is from its place.
    pub fn step(&mut self, seconds: f64, mouse: Point) -> (i32, i32) {
        if let Some(time) = &mut self.slide {
            *time += seconds;
            let done = (*time / if self.shows { SHOW_TIME } else { HIDE_TIME }).min(1.0);
            self.hidden = if self.shows {
                self.from * (1.0 - pop_up(done))
            } else {
                self.from + (1.0 - self.from) * done.powi(3)
            };
            if done >= 1.0 {
                self.slide = None;
            }
        }
        let goal = self.anchor.map(|anchor| {
            let (dx, dy) = (mouse.0 - anchor.0, mouse.1 - anchor.1);
            let follow = 0.75 / (1.0 + dx.hypot(dy) / self.reach);
            (dx * follow, dy * follow)
        });
        self.x.step(seconds, goal.map(|goal| goal.0));
        self.y.step(seconds, goal.map(|goal| goal.1));
        self.position()
    }

    /// Goes to its end at once, for when Windows is set to show no animations.
    pub fn finish(&mut self) -> (i32, i32) {
        self.slide = None;
        self.hidden = if self.shows { 0.0 } else { 1.0 };
        if self.anchor.is_none() {
            (self.x, self.y) = (Axis::default(), Axis::default());
        }
        self.position()
    }

    fn position(&self) -> (i32, i32) {
        (
            (self.hidden * self.away.0 + self.x.pull).round() as i32,
            (self.hidden * self.away.1 + self.y.pull).round() as i32,
        )
    }
}

impl Axis {
    fn is_swinging(&self) -> bool {
        self.spring != 0.0 || self.speed != 0.0
    }

    fn step(&mut self, seconds: f64, goal: Option<f64>) {
        if seconds <= 0.0 {
            return;
        }
        const STEPS: i32 = 8; // Small steps keep it from shaking itself apart after a slow frame.
        let (pull, brake) = if goal.is_some() { HELD } else { FREE };
        for _ in 0..STEPS {
            self.speed -= (pull * self.spring + brake * self.speed) * seconds / STEPS as f64;
            self.spring += self.speed * seconds / STEPS as f64;
        }
        if self.spring.abs() <= 1.0 && self.speed.abs() <= 20.0 {
            (self.spring, self.speed) = (0.0, 0.0);
        }
        if let Some(mouse) = goal {
            // The mouse reports unevenly. Expecting it to go on at its speed, and correcting that a little at each step,
            // evens it out without falling behind.
            let off = mouse - (self.held + self.held_speed * seconds);
            self.held = mouse - off * 0.5;
            self.held_speed += off / seconds * 0.15;
        }
        let pulled = self.held + self.spring;
        self.pull_speed += ((pulled - self.pull) / seconds - self.pull_speed) * 0.4;
        self.pull = pulled;
    }
}

/// Rises quickly, goes slightly past its place, and settles back.
fn pop_up(t: f64) -> f64 {
    const OVERSHOOT: f64 = 0.9;
    1.0 + (OVERSHOOT + 1.0) * (t - 1.0).powi(3) + OVERSHOOT * (t - 1.0).powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f64 = 1.0 / 60.0;

    fn run(motion: &mut Motion, mouse: Point) -> Vec<(i32, i32)> {
        let mut path = vec![];
        while motion.is_moving() && path.len() < 600 {
            path.push(motion.step(FRAME, mouse));
        }
        path
    }

    #[test]
    fn pops_up_slightly_past_its_place_and_hides_again() {
        let mut motion = Motion::new(1.0);
        motion.set_place((0.0, 200.0), (0.0, 0.0));
        motion.slide(true);
        let path = run(&mut motion, (0.0, 0.0));
        assert_eq!((path.len(), path.last()), (26, Some(&(0, 0))));
        let highest = path.iter().map(|p| p.1).min().unwrap();
        assert!((-12..0).contains(&highest), "{highest}");
        motion.slide(false);
        let path = run(&mut motion, (0.0, 0.0));
        assert_eq!((path.len(), path.last()), (18, Some(&(0, 200))));
    }

    #[test]
    fn turning_around_halfway_does_not_jump() {
        let mut motion = Motion::new(1.0);
        motion.set_place((0.0, 200.0), (0.0, 0.0));
        motion.slide(true);
        let mut last = (0..5).map(|_| motion.step(FRAME, (0.0, 0.0))).last().unwrap().1;
        motion.slide(false);
        for (_, y) in run(&mut motion, (0.0, 0.0)) {
            assert!((y - last).abs() < 35, "{last} to {y}");
            last = y;
        }
    }

    #[test]
    fn follows_the_mouse_with_resistance_and_springs_back() {
        let mut motion = Motion::new(1.0);
        motion.shows = true;
        motion.finish();
        motion.hold((500.0, 500.0));
        let near = (0..120).map(|_| motion.step(FRAME, (600.0, 500.0))).last().unwrap();
        let far = (0..120).map(|_| motion.step(FRAME, (1500.0, 500.0))).last().unwrap();
        assert!((60..75).contains(&near.0) && (350..400).contains(&far.0), "{near:?} {far:?}");
        motion.let_go();
        let path = run(&mut motion, (0.0, 0.0));
        assert_eq!(path.last(), Some(&(0, 0)));
        assert!(path.iter().any(|p| p.0 < -5) && path.len() < 120, "swings past once and stops soon: {}", path.len());
    }

    #[test]
    fn springs_across_from_another_edge() {
        let mut motion = Motion::new(1.0);
        motion.shows = true;
        motion.finish();
        motion.set_place((0.0, 0.0), (-700.0, 300.0));
        assert_eq!(motion.position(), (-700, 300));
        assert_eq!(run(&mut motion, (0.0, 0.0)).last(), Some(&(0, 0)));
    }
}
