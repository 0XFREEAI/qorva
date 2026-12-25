use crate::{ensure, Operation, Policy, Result};
use rusqlite::{params, Connection};
use serde::Serialize;

#[derive(Serialize)]
pub struct Budget {
    pub period: i64,
    pub reserved: i64,
    pub settled: i64,
    pub held_fees: i64,
    pub paid_fees: i64,
    pub available: i64,
    pub available_fees: i64,
}

impl Budget {
    pub fn read(db: &Connection, p: &Policy, period: i64) -> Result<Self> {
        let (reserved, held_fees, settled, paid_fees): (i64, i64, i64, i64) = db.query_row(
            "SELECT coalesce(sum(reserved),0), coalesce(sum(held_fees),0),
                 coalesce(sum(settled) FILTER (WHERE period=?1),0),
                 coalesce(sum(paid_fees) FILTER (WHERE period=?1),0) FROM budgets",
            [period],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        let remaining = |limit: i64, held: i64, paid: i64| {
            ensure(
                (0..=limit).contains(&held) && (0..=limit - held).contains(&paid),
                "inconsistent_budget",
            )?;
            Ok::<_, crate::Error>(limit - held - paid)
        };
        let available = remaining(p.limit, reserved, settled)?;
        let available_fees = remaining(p.fee_limit_lamports, held_fees, paid_fees)?;
        Ok(Self {
            period,
            reserved,
            settled,
            held_fees,
            paid_fees,
            available,
            available_fees,
        })
    }
    pub fn reserve(&self, db: &Connection, op: &mut Operation) -> Result<()> {
        let i = &op.intent;
        ensure(
            i.amount <= self.available && i.fee_cap_lamports <= self.available_fees,
            "budget_exceeded",
        )?;
        ensure(
            db.execute(
                "INSERT INTO nonces VALUES(?1,?2) ON CONFLICT DO NOTHING",
                params![i.nonce, op.id],
            )? == 1,
            "nonce_conflict",
        )?;
        db.execute(
            "INSERT INTO budgets(period,reserved,held_fees) VALUES(?1,?2,?3)
          ON CONFLICT(period) DO UPDATE SET reserved=reserved+excluded.reserved,
          held_fees=held_fees+excluded.held_fees",
            params![self.period, i.amount, i.fee_cap_lamports],
        )?;
        op.period = Some(self.period);
        Ok(())
    }
}

// Always resolve against the originating period, including after a rollover.
pub fn finish(db: &Connection, op: &Operation, amount: i64, fee: i64) -> Result<()> {
    ensure(op.phase.holds(), "no_reservation")?;
    let changed = db.execute(
        "UPDATE budgets SET reserved=reserved-?1, held_fees=held_fees-?2,
        settled=settled+?3, paid_fees=paid_fees+?4 WHERE period=?5",
        params![
            op.intent.amount,
            op.intent.fee_cap_lamports,
            amount,
            fee,
            op.period
        ],
    )?;
    ensure(changed == 1, "missing_reservation")
}
