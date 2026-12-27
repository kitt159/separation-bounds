use crate::sqrt::Sqrt;
use std::{
    num::NonZero,
    ops::{Add, Div, Mul, Neg, Sub},
};

#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    u: f64,
    l: f64,
    d: u32,
}

impl Bounds {
    pub fn from_nonzero(c: NonZero<u32>) -> Self {
        Self {
            u: (c.get() as f64).log2(),
            l: 0.0,
            d: 1,
        }
    }

    pub fn bit_bound(&self) -> u32 {
        ((self.d - 1) as f64 * self.u + self.l).ceil() as u32
    }
}

impl Neg for Bounds {
    type Output = Self;

    fn neg(self) -> Self::Output {
        self
    }
}

impl Add for Bounds {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        let a = self.u + rhs.l;
        let b = self.l + rhs.u;
        Self {
            u: a.max(b) + (1.0 + 2.0f64.powf(-(a - b).abs())).log2(),
            l: self.l + rhs.l,
            d: self.d * rhs.d,
        }
    }
}

impl Sub for Bounds {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        self.add(rhs)
    }
}

impl Mul for Bounds {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self::Output {
        Self {
            u: self.u + rhs.u,
            l: self.l + rhs.l,
            d: self.d * rhs.d,
        }
    }
}

impl Div for Bounds {
    type Output = Self;

    fn div(self, rhs: Self) -> Self::Output {
        Self {
            u: self.u + rhs.l,
            l: self.l + rhs.u,
            d: self.d * rhs.d,
        }
    }
}

impl Sqrt for Bounds {
    type Output = Self;

    fn sqrt(self) -> Self {
        let a = (self.u + self.l) / 2.0;
        let (u, l) = if self.u >= self.l {
            (a, self.l)
        } else {
            (self.u, a)
        };
        let d = self.d * 2;
        Self { u, l, d }
    }
}
