// Structs, impl blocks and a linked list on the stack.   nrc /usr/src/nrc/examples/structs.rs -o structs.efi
#![no_main]

extern "C" {
    fn putchar(c: i32) -> i32;
}

struct Point {
    x: i64,
    y: i64,
}

impl Point {
    fn dist2(&self) -> i64 {
        self.x * self.x + self.y * self.y
    }
}

struct Node {
    val: i64,
    next: *mut Node,
}

unsafe fn num(v: i64) {
    if v >= 10 {
        num(v / 10);
    }
    putchar(48 + (v % 10) as i32);
}

#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    let p = Point { x: 3, y: 4 };
    num(p.dist2());
    putchar(10);
    let nil = 0 as *mut Node;
    let mut c = Node { val: 200, next: nil };
    let mut b = Node { val: 100, next: &mut c as *mut Node };
    let mut a = Node { val: 0, next: &mut b as *mut Node };
    let mut n = &mut a as *mut Node;
    let mut total = 0;
    while !n.is_null() {
        num((*n).val);
        putchar(10);
        total += (*n).val;
        n = (*n).next;
    }
    num(total);
    putchar(10);
    0
}
