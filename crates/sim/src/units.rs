//! Structure-of-arrays unit storage. Index = stable slot id; iteration is always ascending.
use crate::{Fx, Vec2Fx};

#[derive(Clone, Debug, Default)]
pub struct Units {
    pub pos_x: Vec<Fx>,
    pub pos_y: Vec<Fx>,
    pub vel_x: Vec<Fx>,
    pub vel_y: Vec<Fx>,
    pub hp: Vec<i32>,
    pub team: Vec<u8>,
    pub kind: Vec<u8>,
    pub cooldown: Vec<u8>,
}

impl Units {
    pub fn with_capacity(n: usize) -> Self {
        Self {
            pos_x: Vec::with_capacity(n),
            pos_y: Vec::with_capacity(n),
            vel_x: Vec::with_capacity(n),
            vel_y: Vec::with_capacity(n),
            hp: Vec::with_capacity(n),
            team: Vec::with_capacity(n),
            kind: Vec::with_capacity(n),
            cooldown: Vec::with_capacity(n),
        }
    }
    pub fn len(&self) -> usize {
        self.pos_x.len()
    }
    pub fn is_empty(&self) -> bool {
        self.pos_x.is_empty()
    }
    pub fn push(&mut self, pos: Vec2Fx, vel: Vec2Fx, hp: i32, team: u8, kind: u8) -> usize {
        self.pos_x.push(pos.x);
        self.pos_y.push(pos.y);
        self.vel_x.push(vel.x);
        self.vel_y.push(vel.y);
        self.hp.push(hp);
        self.team.push(team);
        self.kind.push(kind);
        self.cooldown.push(0);
        self.len() - 1
    }
    pub fn alive(&self, i: usize) -> bool {
        self.hp[i] > 0
    }
    pub fn pos(&self, i: usize) -> Vec2Fx {
        Vec2Fx::new(self.pos_x[i], self.pos_y[i])
    }
    pub fn vel(&self, i: usize) -> Vec2Fx {
        Vec2Fx::new(self.vel_x[i], self.vel_y[i])
    }
}
