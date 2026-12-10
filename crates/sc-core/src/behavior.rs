use crate::expr::eval_when;
use crate::graph::ModuleInstance;
use sc_schema::{ActionDef, BehaviorDef};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub enum RenderEffect {
    Emissive {
        instance_id: String,
        target: String,
        value: f32,
        color: Option<String>,
    },
    MaterialDim {
        instance_id: String,
        target: String,
        value: f32,
    },
    PlayAnim {
        instance_id: String,
        clip: String,
        reverse: bool,
    },
    ShowPanel {
        instance_id: String,
        panel: String,
    },
    DrawSurface {
        instance_id: String,
        surface: String,
    },
}

#[derive(Debug, Clone)]
pub struct ActiveTimer {
    pub name: String,
    pub every: f64,
    pub elapsed: f64,
}

#[derive(Debug, Default)]
pub struct BehaviorRuntime {
    pub timers: BTreeMap<String, Vec<ActiveTimer>>,
    pub rng_seed: u64,
}

impl BehaviorRuntime {
    pub fn new() -> Self {
        Self {
            timers: BTreeMap::new(),
            rng_seed: 0x9E37_79B9_7F4A_7C15,
        }
    }

    fn next_unit_f64(&mut self) -> f64 {
        // Deterministik xorshift64 untuk random_walk tanpa std::rand / I/O
        let mut x = self.rng_seed;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_seed = x;
        (x as f64) / (u64::MAX as f64)
    }

    pub fn dispatch_event(
        &mut self,
        inst: &mut ModuleInstance,
        behavior: &BehaviorDef,
        event_name: &str,
    ) -> (bool, Vec<RenderEffect>) {
        let mut state_changed = false;
        let mut effects = Vec::new();

        let Some(state_def) = behavior.states.get(&inst.current_state) else {
            return (false, effects);
        };

        // Cari transisi yang cocok dengan event dan kondisi `when`
        let mut matched_actions: Option<Vec<ActionDef>> = None;
        for tr in &state_def.on {
            if tr.event != event_name {
                continue;
            }
            let cond_ok = match &tr.when {
                Some(expr) => eval_when(expr, inst).unwrap_or(false),
                None => true,
            };
            if cond_ok {
                matched_actions = Some(tr.actions.clone());
                break;
            }
        }

        let Some(actions) = matched_actions else {
            return (false, effects);
        };

        let mut pending_goto: Option<String> = None;
        for action in &actions {
            self.apply_action(inst, action, &mut pending_goto, &mut effects);
        }

        if let Some(next_state) = pending_goto {
            if next_state != inst.current_state && behavior.states.contains_key(&next_state) {
                inst.current_state = next_state.clone();
                inst.powered = inst.kind == sc_schema::ModuleKind::Utility || next_state != "off";
                state_changed = true;

                // Reset timer milik instance saat pindah state
                self.timers.remove(&inst.id);

                if let Some(next_def) = behavior.states.get(&next_state) {
                    let mut nested_goto = None;
                    for act in &next_def.on_enter {
                        self.apply_action(inst, act, &mut nested_goto, &mut effects);
                    }
                }
            }
        }

        (state_changed, effects)
    }

    pub fn tick_timers(
        &mut self,
        inst: &mut ModuleInstance,
        behavior: &BehaviorDef,
        dt: f64,
    ) -> (bool, Vec<RenderEffect>) {
        let mut due_events = Vec::new();
        if let Some(list) = self.timers.get_mut(&inst.id) {
            for t in list.iter_mut() {
                t.elapsed += dt;
                if t.elapsed >= t.every {
                    t.elapsed -= t.every;
                    due_events.push(format!("timer:{}", t.name));
                }
            }
        }

        let mut any_state_change = false;
        let mut all_effects = Vec::new();
        for ev in due_events {
            let (changed, eff) = self.dispatch_event(inst, behavior, &ev);
            any_state_change |= changed;
            all_effects.extend(eff);
        }
        (any_state_change, all_effects)
    }

    fn apply_action(
        &mut self,
        inst: &mut ModuleInstance,
        action: &ActionDef,
        pending_goto: &mut Option<String>,
        effects: &mut Vec<RenderEffect>,
    ) {
        match action {
            ActionDef::Goto(g) => {
                *pending_goto = Some(g.goto.clone());
            }
            ActionDef::Set(s) => {
                inst.vars.insert(s.set.clone(), s.to.clone());
            }
            ActionDef::Inc(inc) => {
                let curr = inst
                    .vars
                    .get(&inc.inc)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let by = inc.by.unwrap_or(1.0);
                let mut next = curr + by;
                if let Some(max_v) = inc.max {
                    next = next.min(max_v);
                }
                let val = if (next.fract()).abs() < 1e-9 && inc.by.is_none() {
                    Value::from(next.round() as i64)
                } else {
                    Value::from(next)
                };
                inst.vars.insert(inc.inc.clone(), val);
            }
            ActionDef::RandomWalk(rw) => {
                let curr = inst
                    .vars
                    .get(&rw.random_walk)
                    .and_then(|v| v.as_f64())
                    .unwrap_or((rw.min + rw.max) * 0.5);
                let delta = (self.next_unit_f64() * 2.0 - 1.0) * rw.step;
                let next = (curr + delta).clamp(rw.min, rw.max);
                inst.vars
                    .insert(rw.random_walk.clone(), Value::from(next));
            }
            ActionDef::Timer(t) => {
                self.timers
                    .entry(inst.id.clone())
                    .or_default()
                    .push(ActiveTimer {
                        name: t.timer.clone(),
                        every: t.every,
                        elapsed: 0.0,
                    });
            }
            ActionDef::Emissive(e) => {
                effects.push(RenderEffect::Emissive {
                    instance_id: inst.id.clone(),
                    target: e.emissive.clone(),
                    value: e.value,
                    color: e.color.clone(),
                });
            }
            ActionDef::MaterialDim(m) => {
                effects.push(RenderEffect::MaterialDim {
                    instance_id: inst.id.clone(),
                    target: m.material_dim.clone(),
                    value: m.value,
                });
            }
            ActionDef::PlayAnim(p) => {
                effects.push(RenderEffect::PlayAnim {
                    instance_id: inst.id.clone(),
                    clip: p.play_anim.clone(),
                    reverse: p.reverse.unwrap_or(false),
                });
            }
            ActionDef::ShowPanel(sp) => {
                effects.push(RenderEffect::ShowPanel {
                    instance_id: inst.id.clone(),
                    panel: sp.show_panel.clone(),
                });
            }
            ActionDef::Draw(d) => {
                effects.push(RenderEffect::DrawSurface {
                    instance_id: inst.id.clone(),
                    surface: d.draw.clone(),
                });
            }
        }
    }
}
