use super::{err, Budget};
use crate::{
    vault::{Asset, Transaction},
    Diagnostic, Span,
};
use wasmtime::{Caller, Engine, Linker, Store};

pub(super) struct Host {
    pub tx: Option<Transaction<'static>>,
    pub permissions: Option<Vec<bool>>,
    pub span: Span,
    pub remaining: u32,
    pub asset: Option<Asset>,
    pub failure: Option<Diagnostic>,
}

impl Host {
    fn invoke<T>(
        &mut self,
        op: impl FnOnce(&mut Self) -> Result<T, Diagnostic>,
    ) -> wasmtime::Result<T> {
        let result = if self.remaining == 0 {
            Err(err("W_QUOTA", "host call quota exhausted"))
        } else {
            self.remaining -= 1;
            op(self)
        };
        result.map_err(|d| {
            self.failure = Some(d);
            wasmtime::format_err!("vault host rejected call")
        })
    }
    fn withdraw(
        &mut self,
        cap: i64,
        source: i64,
        asset: i64,
        amount: i64,
    ) -> Result<i64, Diagnostic> {
        if cap != 1 || self.asset.is_some() {
            return Err(err("R_OPERATION", "invalid capability handle"));
        }
        let tx = self
            .tx
            .as_mut()
            .ok_or_else(|| err("R_PROFILE", "missing vault"))?;
        self.asset = Some(tx.withdraw(source, asset, amount, self.span)?);
        Ok(2)
    }
    fn deposit(&mut self, handle: i64, destination: i64) -> Result<i64, Diagnostic> {
        if handle != 2 {
            return Err(err("R_MOVED", "invalid asset handle"));
        }
        let asset = self
            .asset
            .take()
            .ok_or_else(|| err("R_MOVED", "no asset in transit"))?;
        self.tx
            .as_mut()
            .ok_or_else(|| err("R_PROFILE", "missing vault"))?
            .deposit(asset, destination, self.span)
    }
    fn guard(&self, index: i64) -> Result<(), Diagnostic> {
        if self
            .permissions
            .as_ref()
            .and_then(|p| p.get(index as usize))
            != Some(&true)
        {
            return Err(err("R_GUARD", "guard denied"));
        }
        Ok(())
    }
}

fn linker(engine: &Engine, vault: bool) -> wasmtime::Result<Linker<Host>> {
    let mut linker = Linker::new(engine);
    if vault {
        linker.func_wrap(
            "qorva",
            "withdraw",
            |mut c: Caller<'_, Host>, cap: i64, source: i64, asset: i64, amount: i64| {
                c.data_mut()
                    .invoke(|h| h.withdraw(cap, source, asset, amount))
            },
        )?;
        linker.func_wrap(
            "qorva",
            "deposit",
            |mut c: Caller<'_, Host>, asset: i64, dest: i64| {
                c.data_mut().invoke(|h| h.deposit(asset, dest))
            },
        )?;
        linker.func_wrap("qorva", "guard", |mut c: Caller<'_, Host>, index: i64| {
            c.data_mut().invoke(|h| h.guard(index))
        })?;
    }
    Ok(linker)
}

pub(super) fn run(
    module: &wasmtime::Module,
    host: Host,
    budget: Budget,
) -> Result<(Host, i64, bool), Diagnostic> {
    let vault = host.tx.is_some();
    let engine = module.engine();
    let mut store = Store::new(engine, host);
    let setup = |e: wasmtime::Error| err("W_ENGINE", e.to_string());
    store.set_fuel(budget.fuel).map_err(setup)?;
    let instance = linker(engine, vault)
        .map_err(setup)?
        .instantiate(&mut store, module)
        .map_err(setup)?;
    let result = if vault {
        instance
            .get_typed_func::<i64, (i64, i64)>(&mut store, "main")
            .map_err(setup)?
            .call(&mut store, 1)
    } else {
        instance
            .get_typed_func::<(), i64>(&mut store, "main")
            .map_err(setup)?
            .call(&mut store, ())
            .map(|v| (v, 1))
    };
    match result {
        Ok((value, tag)) => Ok((store.into_data(), value, tag == 1)),
        Err(e) => {
            if let Some(d) = store.data_mut().failure.take() {
                return Err(d);
            }
            if let Some(wasmtime::Trap::OutOfFuel) = e.downcast_ref::<wasmtime::Trap>() {
                return Err(err("W_FUEL", "Wasmtime fuel exhausted"));
            }
            let trap = instance
                .get_global(&mut store, "error")
                .and_then(|g| g.get(&mut store).i32());
            let code = match trap {
                Some(1) => "R_OVERFLOW",
                Some(2) => "R_ZERO",
                Some(3) => "R_ITERATIONS",
                Some(4) => "R_FUEL",
                Some(5) => "R_DEPTH",
                _ => "W_TRAP",
            };
            Err(err(code, e.to_string()))
        }
    }
}
