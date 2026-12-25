use crate::{
    qir::{Code, Exit, Function as IrFunction, Module},
    syntax::{Op, Type},
    Limits,
};
use wasm_encoder::{
    BlockType::Empty,
    Instruction::*,
    ValType::{I32, I64},
    *,
};

const ERROR: u32 = 0;
const STEPS: u32 = 1;
const DEPTH: u32 = 2;
const WITHDRAW: u32 = 0;
const DEPOSIT: u32 = 1;
const GUARD: u32 = 2;

fn width(t: Type) -> u32 {
    if t == Type::Result {
        2
    } else {
        1
    }
}

pub(super) fn emit(ir: &Module, limits: Limits, vault: bool) -> Vec<u8> {
    let mut m = wasm_encoder::Module::new();
    let mut types = TypeSection::new();
    let mut imports = ImportSection::new();
    if vault {
        for (i, (name, n)) in [("withdraw", 4), ("deposit", 2), ("guard", 1)]
            .into_iter()
            .enumerate()
        {
            types
                .ty()
                .function(vec![I64; n], if i == 2 { vec![] } else { vec![I64] });
            imports.import("qorva", name, EntityType::Function(i as u32));
        }
    }
    let offset = imports.len();
    let mut funcs = FunctionSection::new();
    let mut code = CodeSection::new();
    let mut globals = GlobalSection::new();
    for (ty, expr) in [
        (I32, ConstExpr::i32_const(0)),
        (I64, ConstExpr::i64_const(limits.steps as i64)),
        (I64, ConstExpr::i64_const(0)),
    ] {
        globals.global(
            GlobalType {
                val_type: ty,
                mutable: true,
                shared: false,
            },
            &expr,
        );
    }
    let tick = offset + ir.functions.len() as u32;
    for (i, f) in ir.functions.iter().enumerate() {
        let mut slots = [(0, false); 1024];
        let mut next = 0;
        let mut alloc = |r: usize, t: Type| {
            slots[r] = (next, t == Type::Result);
            next += width(t);
        };
        let params = f.params.iter().copied().map(width).sum::<u32>();
        for (r, &t) in f.params.iter().enumerate() {
            alloc(r, t);
        }
        for b in &f.blocks {
            if let Some(r) = b.payload {
                alloc(r, Type::Int);
            }
            for op in &b.code {
                if let Some(r) = op.out {
                    alloc(r, op.ty);
                }
            }
        }
        types.ty().function(
            vec![I64; params as usize],
            vec![I64; width(f.result) as usize],
        );
        funcs.function(offset + i as u32);
        let mut e = Emitter {
            f,
            slots: &slots,
            offset,
            tick,
            limits,
            saved: next,
            index: i as i64,
            body: Function::new([(next - params + 2 + f.blocks.len() as u32, I64)]),
        };
        e.put(&[Call(tick), GlobalGet(DEPTH), LocalSet(next)]);
        if f.guard.is_some() {
            e.guard();
        }
        e.block(0, None);
        e.put(&[End]);
        code.function(&e.body);
    }
    types.ty().function([], []);
    funcs.function(tick);
    let mut step = Function::new([]);
    for op in [
        GlobalGet(STEPS),
        I64Eqz,
        If(Empty),
        I32Const(4),
        GlobalSet(ERROR),
        Unreachable,
        End,
        GlobalGet(STEPS),
        I64Const(1),
        I64Sub,
        GlobalSet(STEPS),
        End,
    ] {
        step.instruction(&op);
    }
    code.function(&step);
    let mut exports = ExportSection::new();
    exports.export("main", ExportKind::Func, offset + ir.entry as u32);
    exports.export("error", ExportKind::Global, ERROR);
    m.section(&types);
    if vault {
        m.section(&imports);
    }
    m.section(&funcs)
        .section(&globals)
        .section(&exports)
        .section(&code);
    m.finish()
}

struct Emitter<'a> {
    f: &'a IrFunction,
    slots: &'a [(u32, bool)],
    saved: u32,
    body: Function,
    offset: u32,
    tick: u32,
    limits: Limits,
    index: i64,
}
impl Emitter<'_> {
    fn put(&mut self, ops: &[Instruction<'_>]) {
        for op in ops {
            self.body.instruction(op);
        }
    }
    fn guard(&mut self) {
        self.put(&[I64Const(self.index), Call(GUARD)]);
    }
    fn fail_if(&mut self, code: i32) {
        self.put(&[
            If(Empty),
            I32Const(code),
            GlobalSet(ERROR),
            Unreachable,
            End,
        ]);
    }
    fn load(&mut self, r: usize) {
        let (idx, pair) = self.slots[r];
        self.put(&[LocalGet(idx)]);
        if pair {
            self.put(&[LocalGet(idx + 1)]);
        }
    }
    fn store(&mut self, r: usize) {
        let (idx, pair) = self.slots[r];
        if pair {
            self.put(&[LocalSet(idx + 1)]);
        }
        self.put(&[LocalSet(idx)]);
    }
    fn block(&mut self, id: usize, dest: Option<usize>) {
        let block = &self.f.blocks[id];
        for ins in &block.code {
            match &ins.op {
                Code::Enter => {
                    self.put(&[GlobalGet(DEPTH), I64Const(128), I64GeU]);
                    self.fail_if(5);
                    self.put(&[
                        GlobalGet(DEPTH),
                        I64Const(1),
                        I64Add,
                        GlobalSet(DEPTH),
                        Call(self.tick),
                    ]);
                }
                Code::Leave => self.put(&[GlobalGet(DEPTH), I64Const(1), I64Sub, GlobalSet(DEPTH)]),
                Code::Step => self.put(&[Call(self.tick)]),
                Code::Int(n) => self.put(&[I64Const(*n)]),
                Code::Bool(b) => self.put(&[I64Const(i64::from(*b))]),
                Code::Read(r) | Code::Bind(r, _) => self.load(*r),
                Code::Set(r, v) => {
                    self.load(*v);
                    self.store(*r);
                }
                Code::Discard(_) => {}
                Code::Unary(op, r) => {
                    let a = self.slots[*r].0;
                    if *op == Op::Not {
                        self.put(&[LocalGet(a), I64Eqz, I64ExtendI32U]);
                    } else {
                        self.put(&[LocalGet(a), I64Const(i64::MIN), I64Eq]);
                        self.fail_if(1);
                        self.put(&[I64Const(0), LocalGet(a), I64Sub]);
                    }
                }
                Code::Binary(op, a, b) => self.binary(*op, self.slots[*a].0, self.slots[*b].0),
                Code::Pack(v, ok) => {
                    self.load(*v);
                    self.put(&[I64Const(i64::from(*ok))]);
                }
                Code::Call(target, args) => {
                    for r in args {
                        self.load(*r);
                    }
                    self.put(&[Call(self.offset + *target as u32)]);
                }
                Code::Withdraw(args) => {
                    if self.f.guard.is_some() {
                        self.guard();
                    }
                    for r in args {
                        self.load(*r);
                    }
                    self.put(&[Call(WITHDRAW)]);
                }
                Code::Deposit(args) => {
                    if self.f.guard.is_some() {
                        self.guard();
                    }
                    for r in args {
                        self.load(*r);
                    }
                    self.put(&[Call(DEPOSIT)]);
                }
                Code::If(r, yes, no) | Code::Match(r, yes, no) => {
                    let (idx, pair) = self.slots[*r];
                    self.put(&[LocalGet(idx + u32::from(pair)), I32WrapI64, If(Empty)]);
                    for child in [yes, no] {
                        if child == no {
                            self.put(&[Else]);
                        }
                        if let Some(payload) = self.f.blocks[*child].payload {
                            self.put(&[LocalGet(idx)]);
                            self.store(payload);
                        }
                        self.block(*child, ins.out);
                    }
                    self.put(&[End]);
                    continue;
                }
                Code::Repeat(count, child) => {
                    let counter = self.saved + 2 + *child as u32;
                    self.load(*count);
                    // Unsigned comparison also rejects negative signed counts.
                    self.put(&[
                        LocalTee(counter),
                        I64Const(self.limits.iterations as i64),
                        I64GtU,
                    ]);
                    self.fail_if(3);
                    self.put(&[
                        Block(Empty),
                        Loop(Empty),
                        LocalGet(counter),
                        I64Eqz,
                        BrIf(1),
                    ]);
                    self.block(*child, None);
                    self.put(&[
                        LocalGet(counter),
                        I64Const(1),
                        I64Sub,
                        LocalSet(counter),
                        Br(0),
                        End,
                        End,
                    ]);
                }
            }
            if let Some(r) = ins.out {
                self.store(r);
            }
        }
        match block.exit {
            Exit::Return(r) => {
                self.put(&[LocalGet(self.saved), GlobalSet(DEPTH)]);
                self.load(r);
                self.put(&[Return]);
            }
            Exit::Yield(Some(r)) => {
                self.load(r);
                self.store(dest.expect("validated join"));
            }
            Exit::Yield(None) => {}
            Exit::Diverge => self.put(&[Unreachable]),
        }
    }

    fn binary(&mut self, op: Op, a: u32, b: u32) {
        let (x, y, t) = (LocalGet(a), LocalGet(b), self.saved + 1);
        match op {
            Op::Add | Op::Sub => {
                // Compare sign changes against both operands.
                self.put(&[
                    x,
                    y,
                    if op == Op::Add { I64Add } else { I64Sub },
                    LocalSet(t),
                    LocalGet(a),
                    LocalGet(t),
                    I64Xor,
                    LocalGet(b),
                    LocalGet(if op == Op::Add { t } else { a }),
                    I64Xor,
                    I64And,
                    I64Const(0),
                    I64LtS,
                ]);
                self.fail_if(1);
                self.put(&[LocalGet(t)]);
            }
            Op::Mul => {
                self.put(&[
                    x,
                    y,
                    I64Mul,
                    LocalSet(t),
                    LocalGet(a),
                    I64Const(0),
                    I64Ne,
                    If(Empty),
                ]);
                // Avoid trapping inside the quotient check itself.
                self.put(&[
                    LocalGet(t),
                    I64Const(i64::MIN),
                    I64Eq,
                    LocalGet(a),
                    I64Const(-1),
                    I64Eq,
                    I32And,
                ]);
                self.fail_if(1);
                self.put(&[LocalGet(t), LocalGet(a), I64DivS, LocalGet(b), I64Ne]);
                self.fail_if(1);
                self.put(&[End, LocalGet(t)]);
            }
            Op::Div | Op::Rem => {
                self.put(&[LocalGet(b), I64Eqz]);
                self.fail_if(2);
                self.put(&[
                    LocalGet(a),
                    I64Const(i64::MIN),
                    I64Eq,
                    LocalGet(b),
                    I64Const(-1),
                    I64Eq,
                    I32And,
                ]);
                self.fail_if(1);
                self.put(&[x, y, if op == Op::Div { I64DivS } else { I64RemS }]);
            }
            _ => {
                let cmp = match op {
                    Op::Eq => I64Eq,
                    Op::Ne => I64Ne,
                    Op::Lt => I64LtS,
                    Op::Le => I64LeS,
                    Op::Gt => I64GtS,
                    Op::Ge => I64GeS,
                    _ => unreachable!(),
                };
                self.put(&[x, y, cmp, I64ExtendI32U]);
            }
        }
    }
}
