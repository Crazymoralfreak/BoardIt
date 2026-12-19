//! Nets: groups of pins joined by wires. Pins a board joins inside itself (all its GND
//! pins, its 3.3 V pins, its 5 V pins) are one net too.

use std::collections::HashMap;

use crate::model::{End, System};
use crate::parts::{PartDef, PinType};

pub struct Nets {
    of: HashMap<End, usize>,
    pub nets: Vec<Vec<End>>,
}

struct Dsu(Vec<usize>);

impl Dsu {
    fn find(&mut self, x: usize) -> usize {
        let mut r = x;
        while self.0[r] != r {
            r = self.0[r];
        }
        let mut x = x;
        while self.0[x] != r {
            let n = self.0[x];
            self.0[x] = r;
            x = n;
        }
        r
    }
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.0[a] = b;
        }
    }
}

impl Nets {
    pub fn build(sys: &System, lib: &[PartDef]) -> Nets {
        let mut ends: Vec<End> = Vec::new();
        let mut index: HashMap<End, usize> = HashMap::new();
        let mut add = |e: End, ends: &mut Vec<End>| -> usize {
            *index.entry(e.clone()).or_insert_with(|| {
                ends.push(e);
                ends.len() - 1
            })
        };
        let mut internal: Vec<(usize, usize)> = Vec::new();
        for n in &sys.nodes {
            let Some(def) = crate::parts::find(lib, &n.part) else {
                continue;
            };
            let mut first_of: HashMap<String, usize> = HashMap::new();
            for p in &def.pins {
                let i = add(
                    End {
                        node: n.id.clone(),
                        pin: p.id.clone(),
                    },
                    &mut ends,
                );
                let group = match p.kind {
                    PinType::Ground => Some("gnd".to_owned()),
                    PinType::Power if p.source => Some(format!("v{}", (p.v * 10.0).round())),
                    _ => None,
                };
                if let Some(g) = group {
                    match first_of.get(&g) {
                        Some(&f) => internal.push((f, i)),
                        None => {
                            first_of.insert(g, i);
                        }
                    }
                }
            }
            // Rows and rails of a breadboard: every pin of a group is one net.
            for group in &def.bus {
                let mut first = None;
                for pin in group {
                    let e = End {
                        node: n.id.clone(),
                        pin: pin.clone(),
                    };
                    let i = add(e, &mut ends);
                    match first {
                        Some(f) => internal.push((f, i)),
                        None => first = Some(i),
                    }
                }
            }
        }
        let mut wired: Vec<(usize, usize)> = Vec::new();
        for w in &sys.wires {
            let a = add(w.a.clone(), &mut ends);
            let b = add(w.b.clone(), &mut ends);
            wired.push((a, b));
        }
        let mut dsu = Dsu((0..ends.len()).collect());
        for (a, b) in internal.into_iter().chain(wired) {
            dsu.join(a, b);
        }
        let mut root_net: HashMap<usize, usize> = HashMap::new();
        let mut nets: Vec<Vec<End>> = Vec::new();
        let mut of = HashMap::new();
        for (i, e) in ends.into_iter().enumerate() {
            let r = dsu.find(i);
            let k = *root_net.entry(r).or_insert_with(|| {
                nets.push(Vec::new());
                nets.len() - 1
            });
            nets[k].push(e.clone());
            of.insert(e, k);
        }
        Nets { of, nets }
    }

    pub fn net_of(&self, e: &End) -> Option<usize> {
        self.of.get(e).copied()
    }

    pub fn same(&self, a: &End, b: &End) -> bool {
        matches!((self.net_of(a), self.net_of(b)), (Some(x), Some(y)) if x == y)
    }

    /// The other pins on `e`'s net.
    pub fn peers(&self, e: &End) -> impl Iterator<Item = &End> {
        let net = self.net_of(e);
        net.into_iter()
            .flat_map(move |n| self.nets[n].iter())
            .filter(move |x| *x != e)
    }

    /// Is the pin wired to anything outside its own node?
    pub fn wired(&self, e: &End) -> bool {
        self.peers(e).any(|x| x.node != e.node)
    }
}
