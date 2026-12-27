use bounds::Bounds;
use internment::ArcIntern;
use sqrt::Sqrt;
use std::{
    hash::Hash,
    num::NonZero,
    ops::{Add, Div, Mul, Neg, Sub},
};

mod bounds;
mod sqrt;

macro_rules! c {
    ($x:expr) => {
        Expr::from_const($x)
    };
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
enum Expr {
    #[default]
    Zero,
    Node(ExprHandle),
}

type ExprHandle = ArcIntern<ExprNode>;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ExprNode {
    kind: ExprKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum ExprKind {
    Natural(NonZero<u32>),
    Neg(ExprHandle),
    Add(ExprHandle, ExprHandle),
    Sub(ExprHandle, ExprHandle),
    Mul(ExprHandle, ExprHandle),
    Div(ExprHandle, ExprHandle),
    Sqrt(ExprHandle),
}

impl ExprNode {
    fn get_bounds(&self) -> Bounds {
        // FIXME: long expressions will overflow the stack
        match &self.kind {
            ExprKind::Natural(nz) => Bounds::from_nonzero(*nz),
            ExprKind::Neg(expr) => -expr.get_bounds(),
            ExprKind::Add(left, right) => left.get_bounds() + right.get_bounds(),
            ExprKind::Sub(left, right) => left.get_bounds() - right.get_bounds(),
            ExprKind::Mul(left, right) => left.get_bounds() * right.get_bounds(),
            ExprKind::Div(left, right) => left.get_bounds() / right.get_bounds(),
            ExprKind::Sqrt(expr) => expr.get_bounds().sqrt(),
        }
    }

    fn children(&self) -> impl Iterator<Item = &ExprHandle> {
        let (l, r) = match &self.kind {
            ExprKind::Natural(_) => (None, None),
            ExprKind::Neg(e) | ExprKind::Sqrt(e) => (Some(e), None),
            ExprKind::Add(l, r)
            | ExprKind::Sub(l, r)
            | ExprKind::Mul(l, r)
            | ExprKind::Div(l, r) => (Some(l), Some(r)),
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
        self.kind = ExprKind::Natural(NonZero::<u32>::MIN);
        while let Some(expr) = open.pop() {
            if expr.refcount() == 1 {
                open.extend(expr.children().cloned());
            }
        }
    }
}

impl From<ExprKind> for Expr {
    fn from(kind: ExprKind) -> Self {
        Self::Node(ExprHandle::new(ExprNode { kind }))
    }
}

impl Expr {
    fn from_const(c: u32) -> Self {
        match NonZero::new(c) {
            None => Self::Zero,
            Some(nz) => ExprKind::Natural(nz).into(),
        }
    }

    fn bit_bound(&self) -> u32 {
        match self {
            Self::Zero => 0,
            Self::Node(node) => node.get_bounds().bit_bound(),
        }
    }
}

impl Neg for Expr {
    type Output = Self;

    fn neg(self) -> Self::Output {
        match self {
            Self::Zero => Self::Zero,
            Self::Node(node) => ExprKind::Neg(node).into(),
        }
    }
}

impl Add for Expr {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        match (self, rhs) {
            (Self::Zero, expr) | (expr, Self::Zero) => expr,
            (Self::Node(l), Self::Node(r)) => ExprKind::Add(l, r).into(),
        }
    }
}

impl Sub for Expr {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        match (self, rhs) {
            (Self::Zero, Self::Node(node)) => ExprKind::Neg(node).into(),
            (expr, Self::Zero) => expr,
            (Self::Node(l), Self::Node(r)) => ExprKind::Sub(l, r).into(),
        }
    }
}

impl Mul for Expr {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self::Output {
        match (self, rhs) {
            (Self::Zero, _) | (_, Self::Zero) => Self::Zero,
            (Self::Node(l), Self::Node(r)) => ExprKind::Mul(l, r).into(),
        }
    }
}

impl Div for Expr {
    type Output = Self;

    fn div(self, rhs: Self) -> Self::Output {
        // BUG: rhs may be zero even for Node variant
        match (self, rhs) {
            (_, Self::Zero) => panic!("attempt to divide by zero"),
            (Self::Zero, _) => Self::Zero,
            (Self::Node(l), Self::Node(r)) => ExprKind::Div(l, r).into(),
        }
    }
}

impl Sqrt for Expr {
    type Output = Self;

    fn sqrt(self) -> Self {
        // BUG: self may be less than zero
        match self {
            Self::Zero => Self::Zero,
            Self::Node(node) => ExprKind::Sqrt(node).into(),
        }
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
        let expr = -c!(1) / c!(2);
        assert_eq!(expr.bit_bound(), 1);
    }

    #[test]
    fn one_div_four() {
        let expr = c!(1) / c!(4);
        assert_eq!(expr.bit_bound(), 2);
    }

    #[test]
    fn one_div_int_max() {
        let expr = c!(1) / c!(u32::MAX);
        assert_eq!(expr.bit_bound(), 32);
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

    #[test]
    fn negation_is_represented_correctly() {
        let expr_a = c!(1);
        let expr_b = -c!(1);
        assert_ne!(expr_a, expr_b);
    }

    #[test]
    fn subtraction_is_represented_correctly() {
        let expr_a = c!(1) + c!(1);
        let expr_b = c!(1) - c!(1);
        assert_ne!(expr_a, expr_b);
        let expr_a = c!(0) - c!(1);
        let expr_b = -c!(1);
        assert_eq!(expr_a, expr_b);
        let expr_a = c!(0) - c!(0);
        let expr_b = c!(0);
        assert_eq!(expr_a, expr_b);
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

    #[test]
    fn iterative_bit_bound() {
        run_with_small_stack(|stack_size| {
            let expr = (0..stack_size)
                .map(|_| c!(1))
                .fold(c!(0), |acc, expr| acc + expr);
            // TODO rewrite bit_bound
            // add OnceLock<Bounds> to ExprNode and iterate over unique nodes in tree (as dag) and compute all bounds and D (also remove d from Bounds)
            // WARN bacon does not work correctly when test crashes
            expr.bit_bound();
        });
    }

    // #[test]
    // fn TODO() {
    //     let expr = c!(4).sqrt() + c!(4).sqrt();
    //     assert_eq!(expr.bit_bound(), 2);
    // }

    // TODO dokoncit BFMSS sdilenim podstromu - potrebuju aby to fakt bylo BFMSS, jinak to je chybny bound

    // TODO vyresit numericke problemy - intervalova aritmetika

    // TODO integracni testy (vcetne numericky tezkych pripadu) + pub + dokumentace

    // TODO fixnout bugy u div a sqrt - nebo spis zapsat do dokumentace jako limitaci
}
