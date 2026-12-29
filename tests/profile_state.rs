//! Model-based profile histories. Synthetic keys, virtual time and no disk access.
use silex::search::Profile;
use std::f64::consts::LN_2;

const IDS: [&str; 5] = [
    "app:Notes",
    "command:clipboard",
    "ql:test",
    "app:本",
    "file:a\t\\b\n",
];
const ALIASES: [&str; 9] = [
    "",
    " CB ",
    "cb",
    "n",
    " N ",
    "本",
    "🌎🌎🌎🌎",
    "🌎🌎🌎🌎!",
    "n\tz",
];
const TERMS: [&str; 12] = [
    "",
    "a",
    "not",
    " Note ",
    "NOTES",
    "nO",
    "notebook",
    "本",
    "a\tb",
    "a\\nb",
    "12345678901234567890123456789012",
    "123456789012345678901234567890123",
];
const DAY: i64 = 86400;
const EXTRA: &str = "CUSTOM\tretained\t42\n";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Pin(usize, usize),
    Unpin(usize),
    Hide(usize, bool),
    Alias(usize, usize),
    Record(usize, usize),
    Forget(usize, usize),
    Reset(usize),
    Clear,
    Wait(i64),
    Reload,
}

fn generate(mut seed: u64, n: usize) -> Vec<Step> {
    let mut index = |bound: usize| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 32) as usize % bound
    };
    let mut steps = Vec::with_capacity(n);
    for _ in 0..n {
        let id = index(IDS.len());
        let term = index(TERMS.len());
        steps.push(match index(20) {
            0 | 1 => Step::Pin(id, [0, 1, 2, 4, 10, usize::MAX][index(6)]),
            2 => Step::Unpin(id),
            3 | 4 => Step::Hide(id, index(2) == 1),
            5..=7 => Step::Alias(id, index(ALIASES.len())),
            8..=12 => Step::Record(id, term),
            13 => Step::Forget(id, term),
            14 => Step::Reset(id),
            15 => Step::Clear,
            16 | 17 => Step::Wait([1, 60, 3600, DAY, 10 * DAY, 30 * DAY][index(6)]),
            _ => Step::Reload,
        });
    }
    steps
}

// Deletion-based delta debugging. The caller decides whether the *same* failure remains.
// The final pass also tries deleting every single step.
fn shrink(mut steps: Vec<Step>, fails: impl Fn(&[Step]) -> bool) -> Vec<Step> {
    let mut width = steps.len().div_ceil(2);
    while width > 0 {
        let mut start = 0;
        while start + width <= steps.len() {
            let mut trial = steps.clone();
            trial.drain(start..start + width);
            if fails(&trial) {
                steps = trial;
                start = 0;
            } else {
                start += width;
            }
        }
        width /= 2;
    }
    steps
}

// The application stores log timestamps. This oracle stores current linear weights,
// advancing all counters explicitly when virtual time advances.
#[derive(Default)]
struct Model {
    pins: Vec<usize>,
    aliases: [Option<String>; IDS.len()],
    hidden: [bool; IDS.len()],
    global: [f64; IDS.len()],
    usage: [[f64; TERMS.len()]; IDS.len()],
}
fn term(i: usize) -> String {
    TERMS[i].trim().to_lowercase()
}
fn quantize(weight: f64, period: i64) -> f64 {
    if weight == 0. {
        return 0.;
    }
    let seconds = (weight.ln() * period as f64 / LN_2).round();
    (LN_2 * seconds / period as f64).exp()
}
impl Model {
    fn record(&mut self, id: usize, query: usize) {
        self.global[id] += 1.;
        let q = term(query);
        if !(2..=32).contains(&q.len()) {
            return;
        }
        self.usage[id][query] = (self.usage[id][query] + 1.).min(8.);
        for (other, terms) in self.usage.iter_mut().enumerate() {
            if other != id {
                for (j, count) in terms.iter_mut().enumerate() {
                    if term(j).starts_with(&q) {
                        *count /= 8_f64.sqrt();
                    }
                }
            }
        }
    }
    fn wait(&mut self, seconds: i64) {
        for score in &mut self.global {
            *score *= (-LN_2 * seconds as f64 / (10 * DAY) as f64).exp();
        }
        for score in self.usage.iter_mut().flatten() {
            *score *= (-LN_2 * seconds as f64 / (30 * DAY) as f64).exp();
        }
    }
    fn reload(&mut self) {
        for weight in &mut self.global {
            *weight = quantize(*weight, 10 * DAY);
        }
        for weight in self.usage.iter_mut().flatten() {
            *weight = quantize(*weight, 30 * DAY);
        }
    }
    fn alias(&mut self, id: usize, raw: &str) -> bool {
        let name = raw.trim().to_lowercase();
        if name.len() > 16
            || self
                .aliases
                .iter()
                .enumerate()
                .any(|(i, a)| i != id && a.as_ref() == Some(&name))
        {
            return false;
        }
        self.aliases[id] = (!name.is_empty()).then_some(name);
        true
    }
    fn check(&self, p: &Profile, now: i64) -> Result<(), &'static str> {
        if !p
            .pins()
            .iter()
            .map(String::as_str)
            .eq(self.pins.iter().map(|&i| IDS[i]))
        {
            return Err("pin order");
        }
        if p.hidden().len() != self.hidden.iter().filter(|&&x| x).count() {
            return Err("hidden count");
        }
        if p.aliases().len() != self.aliases.iter().flatten().count() {
            return Err("alias count");
        }
        for (i, &id) in IDS.iter().enumerate() {
            if p.hidden().contains(id) != self.hidden[i] {
                return Err("visibility");
            }
            if p.aliases().get(id) != self.aliases[i].as_ref() {
                return Err("alias content");
            }
            let count = self.global[i];
            if (p.global_score(id, now) - count).abs() > 1e-8 {
                return Err("global counter");
            }
            let frequency = (180. * count.ln_1p() / LN_2).round().min(720.) as i64;
            for query in [
                "no", "not", "note", "notes", "notebook", "本", "a\tb", "a\\nb", TERMS[10],
                TERMS[11],
            ] {
                let mut best = 0_f64;
                for (j, &score) in self.usage[i].iter().enumerate().filter(|(_, s)| **s > 0.) {
                    let text = term(j);
                    if text == query {
                        best = best.max(score);
                    } else if query.len() >= 3
                        && let Some(extra) = text.strip_prefix(query)
                    {
                        best = best.max(score / (2_u64 << (extra.len())) as f64);
                    }
                }
                let affinity = if best <= 0.01 {
                    0
                } else {
                    (550. * best.ln_1p() / LN_2).round().min(900.) as i64
                };
                if p.boosts(id, query, now) != (frequency, affinity, best >= 1.85) {
                    return Err("query boost");
                }
            }
        }
        Ok(())
    }
}
fn run(steps: &[Step]) -> Result<(), &'static str> {
    let mut state = Profile::from_tsv("", EXTRA);
    let mut model = Model::default();
    let mut now = 1_700_000_000;
    for &step in steps {
        match step {
            Step::Pin(i, pos) => {
                state.pin(IDS[i], pos);
                if let Some(at) = model.pins.iter().position(|&v| v == i) {
                    model.pins.remove(at);
                }
                if pos >= model.pins.len() {
                    model.pins.push(i);
                } else {
                    model.pins.insert(pos, i);
                }
            }
            Step::Unpin(i) => {
                state.unpin(IDS[i]);
                model.pins.retain(|id| *id != i);
            }
            Step::Alias(i, a) => {
                let alias = ALIASES[a];
                if state.set_alias(IDS[i], alias).is_ok() != model.alias(i, alias) {
                    return Err("alias verdict");
                }
            }
            Step::Hide(i, hidden) => {
                state.hide(IDS[i], hidden);
                model.hidden[i] = hidden;
            }
            Step::Record(i, q) => {
                state.record(IDS[i], TERMS[q], now);
                model.record(i, q);
            }
            Step::Forget(i, q) => {
                state.reset_query(IDS[i], TERMS[q]);
                model.usage[i][q] = 0.;
            }
            Step::Reset(i) => {
                state.reset_item(IDS[i]);
                model.global[i] = 0.;
                model.usage[i].fill(0.);
            }
            Step::Clear => {
                state.reset_usage();
                model.global.fill(0.);
                model.usage.fill([0.; TERMS.len()]);
            }
            Step::Wait(seconds) => {
                now += seconds;
                model.wait(seconds);
            }
            Step::Reload => {
                let overrides = state.overrides_tsv();
                if !overrides.ends_with(EXTRA) {
                    return Err("unrelated data lost");
                }
                state = Profile::from_tsv(&state.usage_tsv(), &overrides);
                if state.overrides_tsv() != overrides {
                    return Err("override round trip");
                }
                model.reload();
            }
        }
        model.check(&state, now)?;
    }
    Ok(())
}
fn verify(seed: u64, steps: Vec<Step>) {
    if let Err(failure) = run(&steps) {
        let reduced = shrink(steps, |trial| run(trial) == Err(failure));
        panic!("{failure}, seed {seed}, minimized sequence {reduced:?}");
    }
}
#[test]
fn profile_matches_independent_model_after_each_transition() {
    for seed in 0..64 {
        let mut steps = generate(seed, 128);
        steps.push(Step::Reload);
        verify(seed, steps);
    }
}
#[test]
fn saturation_prefix_penalty_and_reload_interact() {
    let mut steps = vec![Step::Record(0, 4); 20];
    steps.extend([
        Step::Wait(10 * DAY),
        Step::Reload,
        Step::Record(1, 2),
        Step::Reload,
        Step::Record(1, 3),
        Step::Forget(1, 2),
        Step::Wait(30 * DAY),
        Step::Reload,
        Step::Reset(0),
        Step::Clear,
    ]);
    verify(64, steps);
}
#[test]
fn shrinker_preserves_interaction_and_replays_identically() {
    let mut input = generate(31, 80);
    let pair = [Step::Pin(4, 12), Step::Unpin(4)];
    input.extend(pair);
    input.extend(generate(17, 91));
    let fails = |trial: &[Step]| trial.windows(2).any(|w| w == pair);
    let a = shrink(input.clone(), fails);
    let b = shrink(input, fails);
    assert_eq!(a, pair);
    assert_eq!(a, b);
    assert!(a.iter().enumerate().all(|(i, _)| {
        let mut trial = a.clone();
        trial.remove(i);
        !fails(&trial)
    }));
}
