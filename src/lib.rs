use internment::ArcIntern;
use std::{
    hash::Hash,
    num::NonZero,
    ops::{Add, Div, Mul, Neg, Sub},
};

trait Sqrt {
    type Output;

    fn sqrt(self) -> Self::Output;
}

macro_rules! c {
    ($x:expr) => {
        Expr::from_const($x)
    };
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
struct Expr(ExprHandle);

impl From<ExprNode> for Expr {
    fn from(node: ExprNode) -> Self {
        Self(ExprHandle::new(node))
    }
}

impl Expr {
    fn from_const(c: i32) -> Self {
        Self(ExprHandle::new(ExprNode::from_const(c)))
    }

    fn bit_bound(&self) -> u32 {
        self.0.bit_bound()
    }
}

impl Neg for Expr {
    type Output = Self;

    fn neg(self) -> Self::Output {
        Self(ExprHandle::new(ExprNode::neg((*self.0).clone())))
    }
}

impl Add for Expr {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Self(ExprHandle::new(ExprNode::add(
            (*self.0).clone(),
            (*rhs.0).clone(),
        )))
    }
}

impl Sub for Expr {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        Self(ExprHandle::new(ExprNode::sub(
            (*self.0).clone(),
            (*rhs.0).clone(),
        )))
    }
}

impl Mul for Expr {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self::Output {
        Self(ExprHandle::new(ExprNode::mul(
            (*self.0).clone(),
            (*rhs.0).clone(),
        )))
    }
}

impl Div for Expr {
    type Output = Self;

    fn div(self, rhs: Self) -> Self::Output {
        Self(ExprHandle::new(ExprNode::div(
            (*self.0).clone(),
            (*rhs.0).clone(),
        )))
    }
}

impl Sqrt for Expr {
    type Output = Self;

    fn sqrt(self) -> Self {
        Self(ExprHandle::new(ExprNode::sqrt((*self.0).clone())))
    }
}

type ExprHandle = ArcIntern<ExprNode>;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
enum ExprNode {
    #[default]
    Zero,
    NonZero(NonZero<i32>),
    Add(ExprHandle, ExprHandle),
    Mul(ExprHandle, ExprHandle),
    Div(ExprHandle, ExprHandle),
    Sqrt(ExprHandle),
}

impl ExprNode {
    fn from_const(c: i32) -> Self {
        match NonZero::new(c) {
            None => Self::Zero,
            Some(nz) => Self::NonZero(nz),
        }
    }

    fn bit_bound(&self) -> u32 {
        match self {
            Self::Zero => 0,
            other => other.get_bounds().bit_bound(),
        }
    }

    fn get_bounds(&self) -> Bounds {
        // FIXME: long expressions will overflow the stack
        match self {
            Self::Zero => panic!("bounds are not defined for 0"),
            Self::NonZero(nz) => Bounds::from_nonzero(*nz),
            Self::Add(left, right) => left.get_bounds() + right.get_bounds(),
            Self::Mul(left, right) => left.get_bounds() * right.get_bounds(),
            Self::Div(left, right) => left.get_bounds() / right.get_bounds(),
            Self::Sqrt(expr) => expr.get_bounds().sqrt(),
        }
    }
}

impl Neg for ExprNode {
    type Output = Self;

    fn neg(self) -> Self::Output {
        self
    }
}

impl Add for ExprNode {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        match (self, rhs) {
            (Self::Zero, expr) | (expr, Self::Zero) => expr,
            (l, r) => Self::Add(ExprHandle::new(l), ExprHandle::new(r)),
        }
    }
}

impl Sub for ExprNode {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        self.add(rhs)
    }
}

impl Mul for ExprNode {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self::Output {
        match (self, rhs) {
            (Self::Zero, _) | (_, Self::Zero) => Self::Zero,
            (l, r) => Self::Mul(ExprHandle::new(l), ExprHandle::new(r)),
        }
    }
}

impl Div for ExprNode {
    type Output = Self;

    fn div(self, rhs: Self) -> Self::Output {
        // BUG: rhs may be zero even for bounded variant
        match (self, rhs) {
            (_, Self::Zero) => panic!("attempt to divide by zero"),
            (Self::Zero, _) => Self::Zero,
            (l, r) => Self::Div(ExprHandle::new(l), ExprHandle::new(r)),
        }
    }
}

impl Sqrt for ExprNode {
    type Output = Self;

    fn sqrt(self) -> Self {
        // BUG: self may be less than zero
        match self {
            Self::Zero => Self::Zero,
            expr => Self::Sqrt(ExprHandle::new(expr)),
        }
    }
}

impl ExprNode {
    fn children(&self) -> impl Iterator<Item = &ExprHandle> {
        let (l, r) = match self {
            ExprNode::Zero | ExprNode::NonZero(_) => (None, None),
            ExprNode::Sqrt(e) => (Some(e), None),
            ExprNode::Add(l, r) | ExprNode::Mul(l, r) | ExprNode::Div(l, r) => (Some(l), Some(r)),
        };
        l.into_iter().chain(r)
    }
}

impl Drop for ExprNode {
    fn drop(&mut self) {
        let will_survive =
            |c: &ExprHandle| c.refcount() > self.children().filter(|&e| c == e).count();
        if self.children().all(will_survive) {
            return;
        }
        let mut open: Vec<_> = self.children().cloned().collect();
        *self = ExprNode::Zero;
        while let Some(expr) = open.pop() {
            if expr.refcount() == 1 {
                open.extend(expr.children().cloned());
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Bounds {
    u: f64,
    l: f64,
    d: u32,
}

impl Bounds {
    fn from_nonzero(c: NonZero<i32>) -> Self {
        Self {
            u: (c.unsigned_abs().get() as f64).log2(),
            l: 0.0,
            d: 1,
        }
    }

    fn bit_bound(&self) -> u32 {
        ((self.d - 1) as f64 * self.u + self.l).ceil() as u32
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn const_zero() {
        let expr = c!(0);
        assert_eq!(expr.bit_bound(), 0);
    }

    #[test]
    fn one_plus_one() {
        let expr = c!(1) + c!(1);
        assert_eq!(expr.bit_bound(), 0);
    }

    #[test]
    fn one_div_two() {
        let expr = c!(1) / c!(2);
        assert_eq!(expr.bit_bound(), 1);
    }

    #[test]
    fn neg_one_div_two() {
        let expr = c!(-1) / c!(2);
        assert_eq!(expr.bit_bound(), 1);
    }

    #[test]
    fn one_div_four() {
        let expr = c!(1) / c!(4);
        assert_eq!(expr.bit_bound(), 2);
    }

    #[test]
    fn one_div_int_min() {
        let expr = c!(1) / c!(i32::MIN);
        assert_eq!(expr.bit_bound(), 31);
    }

    #[test]
    fn half_minus_third() {
        let expr = c!(1) / c!(2) - c!(1) / c!(3);
        assert_eq!(expr.bit_bound(), 3);
    }

    #[test]
    fn third_minus_fourth() {
        let expr = c!(1) / c!(3) - c!(1) / c!(4);
        assert_eq!(expr.bit_bound(), 4);
    }

    #[test]
    fn half_times_half() {
        let expr = (c!(1) / c!(2)) * (c!(1) / c!(2));
        assert_eq!(expr.bit_bound(), 2);
    }

    #[test]
    fn half_times_third() {
        let expr = (c!(1) / c!(2)) * (c!(1) / c!(3));
        assert_eq!(expr.bit_bound(), 3);
    }

    #[test]
    fn sqrt_half_times_sqrt_third() {
        let expr = (c!(1) / c!(2)).sqrt() * (c!(1) / c!(3)).sqrt();
        assert_eq!(expr.bit_bound(), 2);
    }

    #[test]
    fn sqrt_two() {
        let expr = c!(2).sqrt();
        assert_eq!(expr.bit_bound(), 1);
    }

    #[test]
    fn sqrt_five() {
        let expr = c!(5).sqrt();
        assert_eq!(expr.bit_bound(), 2);
    }

    #[test]
    fn sqrt_half() {
        let expr = (c!(1) / c!(2)).sqrt();
        assert_eq!(expr.bit_bound(), 1);
    }

    #[test]
    fn sqrt_three_halfs() {
        let expr = (c!(3) / c!(2)).sqrt();
        assert_eq!(expr.bit_bound(), 3);
    }

    #[test]
    fn sqrt_sqrt_7_over_33() {
        let expr = (c!(7) / c!(33)).sqrt().sqrt();
        assert_eq!(expr.bit_bound(), 12);
    }

    #[test]
    fn sqrt_half_minus_third() {
        let expr = (c!(1) / c!(2) - c!(1) / c!(3)).sqrt();
        assert_eq!(expr.bit_bound(), 5);
    }

    #[test]
    fn two_sqrt_two() {
        let expr = c!(2) * c!(2).sqrt();
        assert_eq!(expr.bit_bound(), 2);
    }

    #[test]
    fn two_sqrt_two_minus_sqrt_eight() {
        let expr = c!(2) * c!(2).sqrt() - c!(8).sqrt();
        assert_eq!(expr.bit_bound(), 8);
    }

    #[test]
    fn sqrt_half_div_two() {
        let expr = (c!(2) / (c!(1) / c!(2))).sqrt();
        assert_eq!(expr.bit_bound(), 1);
    }

    #[test]
    fn sqrt_two_div_sqrt_three() {
        let expr = c!(2).sqrt() / c!(3).sqrt();
        assert_eq!(expr.bit_bound(), 3);
    }

    #[test]
    fn complex_zero() {
        let expr = (c!(2).sqrt() + c!(3).sqrt()) - (c!(5) + c!(2) * c!(6).sqrt()).sqrt();
        assert_eq!(expr.bit_bound(), 40);
    }

    #[test]
    fn sqrt_zero_plus_half() {
        let expr = c!(0).sqrt() + c!(1) / c!(2);
        assert_eq!(expr.bit_bound(), 1);
    }

    #[test]
    fn zero_plus_zero() {
        let expr = c!(0) + c!(0);
        assert_eq!(expr.bit_bound(), 0);
    }

    #[test]
    fn one_plus_zero() {
        let expr = c!(1) + c!(0);
        assert_eq!(expr.bit_bound(), 0);
    }

    #[test]
    fn zero_minus_zero() {
        let expr = c!(0) - c!(0);
        assert_eq!(expr.bit_bound(), 0);
    }

    #[test]
    fn zero_minus_one() {
        let expr = c!(0) - c!(1);
        assert_eq!(expr.bit_bound(), 0);
    }

    #[test]
    fn one_minus_zero() {
        let expr = c!(1) - c!(0);
        assert_eq!(expr.bit_bound(), 0);
    }

    #[test]
    fn zero_times_zero() {
        let expr = c!(0) * c!(0);
        assert_eq!(expr.bit_bound(), 0);
    }

    #[test]
    fn zero_times_one() {
        let expr = c!(0) * c!(1);
        assert_eq!(expr.bit_bound(), 0);
    }

    #[test]
    fn one_times_zero() {
        let expr = c!(1) * c!(0);
        assert_eq!(expr.bit_bound(), 0);
    }

    #[test]
    #[should_panic(expected = "attempt to divide by zero")]
    fn zero_div_zero() {
        let _ = c!(0) / c!(0);
    }

    #[test]
    fn zero_div_one() {
        let expr = c!(0) / c!(1);
        assert_eq!(expr.bit_bound(), 0);
    }

    #[test]
    fn neg_zero() {
        let expr = -c!(0);
        assert_eq!(expr.bit_bound(), 0);
    }

    #[test]
    fn neg_expr() {
        let expr = -(c!(1) / c!(2)).sqrt();
        assert_eq!(expr.bit_bound(), 1);
    }

    fn run_with_small_stack<F: FnOnce(usize) + Send + 'static>(f: F) {
        use std::time::Duration;
        const TIME_LIMIT: Duration = Duration::from_secs(5);
        const MAX_STACK_SIZE: usize = 32 * 1024;
        let (tx, rx) = std::sync::mpsc::channel();
        let handle = std::thread::Builder::new()
            .name(String::from("small_stack_thread"))
            .stack_size(MAX_STACK_SIZE)
            .spawn(move || {
                assert!(stacker::remaining_stack().unwrap() <= MAX_STACK_SIZE);
                f(MAX_STACK_SIZE);
                tx.send(()).unwrap();
            })
            .unwrap();
        rx.recv_timeout(TIME_LIMIT).unwrap();
        handle.join().unwrap();
    }

    #[test]
    fn iterative_drop() {
        run_with_small_stack(|stack_size| {
            drop(
                (0..stack_size)
                    .map(|_| c!(1))
                    .fold(c!(0), |acc, expr| acc + expr),
            );
        });
        run_with_small_stack(|stack_size| {
            drop((0..stack_size).fold(c!(2), |acc, _| acc.sqrt()));
        });
        run_with_small_stack(|stack_size| {
            drop((0..stack_size).fold(c!(1), |acc, _| acc.clone() + acc));
        });
    }
}
