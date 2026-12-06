//! `notional(price, qty, rounding)`: price times quantity at the 10^-8 scale, through 128-bit integers.

use niscoa_types::{Notional, Price, Qty, Rounding, SCALE, notional};
use proptest::prelude::*;

const S: u128 = SCALE as u128;

fn n(price_raw: i64, qty_raw: u64, rounding: Rounding) -> i128 {
    notional(Price::from_raw(price_raw), Qty::from_raw(qty_raw), rounding).raw()
}

#[test]
fn exact_products_do_not_depend_on_rounding() {
    let price = Price::parse("43782").unwrap();
    let qty = Qty::parse("0.00125").unwrap();
    for rounding in [Rounding::Down, Rounding::Up, Rounding::HalfEven] {
        // 43782 x 0.00125 = 54.7275
        assert_eq!(
            notional(price, qty, rounding),
            Notional::from_raw(5_472_750_000),
            "{rounding:?}"
        );
        assert_eq!(notional(price, qty, rounding).to_string(), "54.7275");
        assert_eq!(n(0, 123_456_789, rounding), 0);
        assert_eq!(n(123_456_789, 0, rounding), 0);
        assert_eq!(n(100_000_000, 100_000_000, rounding), 100_000_000, "1 x 1 = 1");
    }
}

#[test]
fn rounding_modes_on_the_last_unit() {
    // (price raw, qty raw) -> exact result in raw units, then Down / Up / HalfEven.
    let cases: &[(i64, u64, &str, [i128; 3])] = &[
        (3, 50_000_000, "1.5", [1, 2, 2]),
        (5, 50_000_000, "2.5", [2, 3, 2]),
        (7, 50_000_000, "3.5", [3, 4, 4]),
        (1, 1, "0.00000001", [0, 1, 0]),
        (1, 49_999_999, "0.49999999", [0, 1, 0]),
        (1, 50_000_000, "0.5", [0, 1, 0]),
        (1, 50_000_001, "0.50000001", [0, 1, 1]),
        (1, 99_999_999, "0.99999999", [0, 1, 1]),
        (1, 150_000_000, "1.5", [1, 2, 2]),
        (1, 250_000_000, "2.5", [2, 3, 2]),
        (1, 250_000_001, "2.50000001", [2, 3, 3]),
    ];
    for (price, qty, exact, [down, up, half_even]) in cases {
        assert_eq!(
            n(*price, *qty, Rounding::Down),
            *down,
            "{price} x {qty} = {exact} raw, Down"
        );
        assert_eq!(
            n(*price, *qty, Rounding::Up),
            *up,
            "{price} x {qty} = {exact} raw, Up"
        );
        assert_eq!(
            n(*price, *qty, Rounding::HalfEven),
            *half_even,
            "{price} x {qty} = {exact} raw, HalfEven"
        );
    }
}

#[test]
fn negative_prices_round_by_magnitude() {
    // Down is toward zero and Up is away from zero, so the sign never changes the digits.
    assert_eq!(n(-3, 50_000_000, Rounding::Down), -1);
    assert_eq!(n(-3, 50_000_000, Rounding::Up), -2);
    assert_eq!(n(-3, 50_000_000, Rounding::HalfEven), -2);
    assert_eq!(n(-5, 50_000_000, Rounding::Down), -2);
    assert_eq!(n(-5, 50_000_000, Rounding::Up), -3);
    assert_eq!(n(-5, 50_000_000, Rounding::HalfEven), -2);
    assert_eq!(n(-1, 1, Rounding::Down), 0);
    assert_eq!(n(-1, 1, Rounding::Up), -1);
}

#[test]
fn result_can_exceed_i64() {
    // Engine brief: 150,000 x 1,000,000 has raw value 1.5e19, above i64::MAX (about 9.22e18).
    let value = notional(
        Price::parse("150000").unwrap(),
        Qty::parse("1000000").unwrap(),
        Rounding::Down,
    );
    assert_eq!(value.raw(), 15_000_000_000_000_000_000);
    assert!(value.raw() > i128::from(i64::MAX));
    assert_eq!(value.to_string(), "150000000000");
}

#[test]
fn extreme_operands_fit_in_128_bits() {
    // (2^63 - 1)(2^64 - 1) = 170141183460469231704017187605319778305 < 2^127.
    let product = u128::from(i64::MAX.unsigned_abs()) * u128::from(u64::MAX);
    assert_eq!(product, 170_141_183_460_469_231_704_017_187_605_319_778_305);
    assert!(product < 1u128 << 127);
    assert_eq!(
        (product / S, product % S),
        (1_701_411_834_604_692_317_040_171_876_053, 19_778_305)
    );
    assert_eq!(
        n(i64::MAX, u64::MAX, Rounding::Down),
        1_701_411_834_604_692_317_040_171_876_053
    );
    assert_eq!(
        n(i64::MAX, u64::MAX, Rounding::HalfEven),
        1_701_411_834_604_692_317_040_171_876_053
    );
    assert_eq!(
        n(i64::MAX, u64::MAX, Rounding::Up),
        1_701_411_834_604_692_317_040_171_876_054
    );

    // 2^63 (2^64 - 1) = 170141183460469231722463931679029329920, still below 2^127.
    let product = u128::from(i64::MIN.unsigned_abs()) * u128::from(u64::MAX);
    assert_eq!(product, 170_141_183_460_469_231_722_463_931_679_029_329_920);
    assert!(product < 1u128 << 127);
    assert_eq!(
        n(i64::MIN, u64::MAX, Rounding::Down),
        -1_701_411_834_604_692_317_224_639_316_790
    );
    assert_eq!(
        n(i64::MIN, u64::MAX, Rounding::HalfEven),
        -1_701_411_834_604_692_317_224_639_316_790
    );
    assert_eq!(
        n(i64::MIN, u64::MAX, Rounding::Up),
        -1_701_411_834_604_692_317_224_639_316_791
    );
}

/// Textbook rounding of `product / 10^8` on unsigned 128-bit integers.
fn reference(product: u128, rounding: Rounding) -> u128 {
    let (quotient, remainder) = (product / S, product % S);
    let round_up = match rounding {
        Rounding::Down => false,
        Rounding::Up => remainder > 0,
        Rounding::HalfEven => 2 * remainder > S || (2 * remainder == S && quotient % 2 == 1),
    };
    quotient + u128::from(round_up)
}

fn operands() -> impl Strategy<Value = (i64, u64)> {
    prop_oneof![
        // anything at all
        4 => (any::<i64>(), any::<u64>()),
        // realistic magnitudes: prices up to 10 million, quantities up to 100 thousand
        4 => (-1_000_000_000_000_000i64..1_000_000_000_000_000, 0u64..10_000_000_000_000),
        // tiny operands, where the remainder decides everything
        3 => (-2_000i64..2_000, 0u64..400_000_000),
        // products that land exactly on a half unit or a whole unit
        2 => (-10_000i64..10_000, (0u64..2_000).prop_map(|k| k * 50_000_000)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(6000))]

    #[test]
    fn matches_u128_reference((price, qty) in operands()) {
        let product = u128::from(price.unsigned_abs()) * u128::from(qty);
        for rounding in [Rounding::Down, Rounding::Up, Rounding::HalfEven] {
            let want = reference(product, rounding) as i128;
            let want = if price < 0 { -want } else { want };
            prop_assert_eq!(n(price, qty, rounding), want, "{} x {} {:?}", price, qty, rounding);
        }
    }

    /// The definition of each mode, stated as bounds on the exact product rather than as a formula.
    #[test]
    fn each_mode_brackets_the_exact_product((price, qty) in operands()) {
        let exact = u128::from(price.unsigned_abs()) * u128::from(qty);
        let down = n(price, qty, Rounding::Down).unsigned_abs();
        let up = n(price, qty, Rounding::Up).unsigned_abs();
        let nearest = n(price, qty, Rounding::HalfEven).unsigned_abs();

        prop_assert!(down * S <= exact && exact < (down + 1) * S, "Down is the floor of the magnitude");
        prop_assert!(up * S >= exact && (up == 0 || (up - 1) * S < exact), "Up is the ceiling of the magnitude");
        let error = exact.abs_diff(nearest * S);
        prop_assert!(2 * error <= S, "HalfEven is within half a unit");
        if 2 * error == S {
            prop_assert_eq!(nearest % 2, 0, "ties go to the even neighbour");
        }
        prop_assert!(down <= nearest && nearest <= up && up - down <= 1);
        if exact % S == 0 {
            prop_assert!(down == up && up == nearest && down == exact / S, "exact products are never adjusted");
        }
    }

    #[test]
    fn sign_of_the_price_only_flips_the_sign((price, qty) in operands(), mode in 0usize..3) {
        prop_assume!(price != i64::MIN);
        let rounding = [Rounding::Down, Rounding::Up, Rounding::HalfEven][mode];
        prop_assert_eq!(n(-price, qty, rounding), -n(price, qty, rounding));
    }
}
