use num_bigint::BigUint;
use sea_orm::{ConnectionTrait, DbErr};

use super::storage::{exec, invalid, row};

pub(super) struct Band {
    pub(super) first: BigUint,
    pub(super) step: BigUint,
    pub(super) high_water: BigUint,
}

impl Band {
    pub(super) fn new(first: BigUint, step: BigUint) -> Self {
        Self {
            high_water: first.clone(),
            first,
            step,
        }
    }

    pub(super) fn next_at_or_after(&self, bound: Option<BigUint>) -> BigUint {
        let Some(bound) = bound.filter(|bound| bound > &self.first) else {
            return self.first.clone();
        };
        let offset = &bound - &self.first;
        let remainder = offset % &self.step;
        if remainder == BigUint::ZERO {
            bound
        } else {
            bound + &self.step - remainder
        }
    }

    pub(super) fn split(&self) -> (Self, Self) {
        let first = self.next_at_or_after(Some(self.high_water.clone()));
        let next = &first + &self.step;
        let step = &self.step * 2_u32;
        (Self::new(first, step.clone()), Self::new(next, step))
    }
}

pub(super) fn parse(value: &str) -> Result<BigUint, DbErr> {
    value.parse().map_err(|_| invalid("overflow progression"))
}

pub(super) async fn read(db: &impl ConnectionTrait, mac: &str) -> Result<Band, DbErr> {
    let record = row(
        db,
        "SELECT first_number, step, high_water FROM board_number_bands WHERE owner_mac = ?",
        [mac.into()],
    )
    .await?
    .ok_or_else(|| invalid("owner without overflow progression"))?;
    let first = parse(&record.try_get::<String>("", "first_number")?)?;
    let step = parse(&record.try_get::<String>("", "step")?)?;
    let high_water = parse(&record.try_get::<String>("", "high_water")?)?;
    if step == BigUint::ZERO || high_water < first {
        return Err(invalid("overflow progression"));
    }
    Ok(Band {
        first,
        step,
        high_water,
    })
}

pub(super) async fn store(db: &impl ConnectionTrait, mac: &str, band: &Band) -> Result<(), DbErr> {
    exec(db, "INSERT INTO board_number_bands(owner_mac, first_number, step, high_water) VALUES (?, ?, ?, ?)
        ON CONFLICT(owner_mac) DO UPDATE SET first_number=excluded.first_number, step=excluded.step, high_water=excluded.high_water",
        [mac.into(), band.first.to_string().into(), band.step.to_string().into(), band.high_water.to_string().into()]).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn splits_preserve_every_issued_number_and_remain_disjoint() {
        let mut issued = BTreeSet::new();
        let mut bands = vec![Band::new(
            parse("9223372036854775808000000").unwrap(),
            1_u32.into(),
        )];
        for round in 0..12 {
            let index = round % bands.len();
            let mut parent = bands.remove(index);
            let prior = parent.next_at_or_after(None);
            assert!(issued.insert(prior.clone()));
            parent.high_water = &prior + &parent.step;
            let (donor, guest) = parent.split();
            bands.extend([donor, guest]);
        }
        for band in bands {
            let mut next = band.first;
            for _ in 0..100 {
                assert!(issued.insert(next.clone()));
                next += &band.step;
            }
        }
    }
}
