use crate::models::{Promo, PromoKind};

pub fn discount_for(subtotal: i64, promo: &Promo) -> i64 {
    let raw = match promo.kind {
        PromoKind::Percent => subtotal * promo.value.clamp(0, 100) / 100,
        PromoKind::Fixed => promo.value,
    };
    raw.clamp(0, subtotal.max(0))
}

pub fn total(subtotal: i64, discount: i64) -> i64 {
    (subtotal - discount).max(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn promo(kind: PromoKind, value: i64) -> Promo {
        Promo {
            id: 0,
            code: "TEST".to_owned(),
            kind,
            value,
            is_active: true,
        }
    }

    #[test]
    fn percent_discount_is_rounded_down() {
        assert_eq!(discount_for(249, &promo(PromoKind::Percent, 20)), 49);
        assert_eq!(discount_for(1690, &promo(PromoKind::Percent, 50)), 845);
    }

    #[test]
    fn fixed_discount_is_capped_by_price() {
        assert_eq!(discount_for(590, &promo(PromoKind::Fixed, 100)), 100);
        assert_eq!(discount_for(90, &promo(PromoKind::Fixed, 100)), 90);
    }

    #[test]
    fn percent_is_limited_to_one_hundred() {
        assert_eq!(discount_for(500, &promo(PromoKind::Percent, 250)), 500);
    }

    #[test]
    fn total_never_goes_negative() {
        assert_eq!(total(249, 49), 200);
        assert_eq!(total(100, 500), 0);
    }
}
