// Advent of Code 2025, day 8: join the closest pairs of points (junction boxes in 3D) into circuits. Prints two lines:
// part one, the sizes of the three largest circuits multiplied after joining the closest pairs; part two, the X
// coordinates multiplied of the pair that finally puts everything into one circuit.
//   nrc /usr/src/nrc/examples/aoc2025/day08.rs -o /tmp/day08.efi
//   /tmp/day08.efi my-input.txt [pairs]   (default: input.txt, 1000 pairs; the puzzle's example uses 10)
#![no_main]
#![allow(warnings)]

include!("lib/input.rs");

#[derive(Clone, Copy)]
struct Point {
    x: i64,
    y: i64,
    z: i64,
}

#[derive(Clone, Copy)]
struct Pair {
    distance: i64, // squared: it orders the pairs just as well
    a: usize,
    b: usize,
}

const MAX_POINTS: usize = 2000;
const MAX_PAIRS: usize = 4000;

static mut POINTS: [Point; MAX_POINTS] = [Point { x: 0, y: 0, z: 0 }; MAX_POINTS];
// the closest pairs seen so far, as a heap with the farthest of them on top
static mut HEAP: [Pair; MAX_PAIRS] = [Pair { distance: 0, a: 0, b: 0 }; MAX_PAIRS];
// union-find: PARENT leads to a circuit's representative, SIZE holds its number of boxes there
static mut PARENT: [usize; MAX_POINTS] = [0; MAX_POINTS];
static mut SIZE: [u64; MAX_POINTS] = [0; MAX_POINTS];

fn distance(p: &Point, q: &Point) -> i64 {
    let (dx, dy, dz) = (p.x - q.x, p.y - q.y, p.z - q.z);
    dx * dx + dy * dy + dz * dz
}

fn sift_up(heap: &mut [Pair], mut i: usize) {
    while i > 0 && heap[(i - 1) / 2].distance < heap[i].distance {
        let up = (i - 1) / 2;
        let t = heap[up];
        heap[up] = heap[i];
        heap[i] = t;
        i = up;
    }
}

fn sift_down(heap: &mut [Pair]) {
    let mut i: usize = 0;
    loop {
        let mut far = i;
        for child in 2 * i + 1..2 * i + 3 {
            if child < heap.len() && heap[child].distance > heap[far].distance {
                far = child;
            }
        }
        if far == i {
            break;
        }
        let t = heap[far];
        heap[far] = heap[i];
        heap[i] = t;
        i = far;
    }
}

unsafe fn root(mut i: usize) -> usize {
    while PARENT[i] != i {
        PARENT[i] = PARENT[PARENT[i]]; // shorten the path while walking it
        i = PARENT[i];
    }
    i
}

unsafe fn join(a: usize, b: usize) {
    let (x, y) = (root(a), root(b));
    if x != y {
        PARENT[y] = x;
        SIZE[x] += SIZE[y];
        SIZE[y] = 0;
    }
}

// Part two. Joining closest pairs first until all is one circuit builds the minimum spanning tree, and the pair that
// completes it is that tree's longest link. Prim's method finds the tree: grow it from one point, always taking the
// nearest point outside.
static mut IN_TREE: [bool; MAX_POINTS] = [false; MAX_POINTS];
static mut NEAR: [i64; MAX_POINTS] = [0; MAX_POINTS]; // the distance from each outside point to the tree
static mut VIA: [usize; MAX_POINTS] = [0; MAX_POINTS]; // and the tree point it is that near to

unsafe fn last_link(count: usize) -> u64 {
    for i in 0..count {
        IN_TREE[i] = false;
        NEAR[i] = distance(&POINTS[0], &POINTS[i]);
        VIA[i] = 0;
    }
    if count < 2 {
        return 0;
    }
    IN_TREE[0] = true;
    let mut longest: i64 = -1;
    let mut product: i64 = 0;
    for step in 1..count {
        let mut next = count;
        for i in 0..count {
            if !IN_TREE[i] && (next == count || NEAR[i] < NEAR[next]) {
                next = i;
            }
        }
        IN_TREE[next] = true;
        if NEAR[next] > longest {
            longest = NEAR[next];
            product = POINTS[next].x * POINTS[VIA[next]].x;
        }
        for i in 0..count {
            if !IN_TREE[i] {
                let d = distance(&POINTS[next], &POINTS[i]);
                if d < NEAR[i] {
                    NEAR[i] = d;
                    VIA[i] = next;
                }
            }
        }
    }
    product as u64
}

// reads x,y,z lines; returns the number of points
unsafe fn parse(input: &[u8]) -> usize {
    let mut count: usize = 0;
    let mut v = [0i64; 3];
    let mut part: usize = 0;
    let mut digits_seen = false;
    for i in 0..input.len() + 1 {
        let byte = if i < input.len() { input[i] } else { b'\n' };
        match byte {
            b'0'..=b'9' => {
                v[part] = v[part] * 10 + (byte - b'0') as i64;
                digits_seen = true;
            }
            b',' if part < 2 => part += 1,
            b'\n' if digits_seen => {
                if count == MAX_POINTS {
                    exit(2);
                }
                POINTS[count] = Point { x: v[0], y: v[1], z: v[2] };
                count += 1;
                v = [0i64; 3];
                part = 0;
                digits_seen = false;
            }
            _ => {}
        }
    }
    count
}

// a decimal number given as an argument
unsafe fn number(s: *const u8) -> usize {
    let mut n: usize = 0;
    let mut i: usize = 0;
    while *s.add(i) >= b'0' && *s.add(i) <= b'9' {
        n = n * 10 + (*s.add(i) - b'0') as usize;
        i += 1;
    }
    n
}

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    let count = parse(read_input(argc, argv));
    let wanted = if argc > 2 { number(*argv.add(2)) } else { 1000 };
    if wanted == 0 || wanted > MAX_PAIRS {
        return 2;
    }
    let mut kept: usize = 0;
    for a in 0..count {
        for b in a + 1..count {
            let d = distance(&POINTS[a], &POINTS[b]);
            if kept < wanted {
                HEAP[kept] = Pair { distance: d, a: a, b: b };
                sift_up(&mut HEAP[..wanted], kept);
                kept += 1;
            } else if d < HEAP[0].distance {
                HEAP[0] = Pair { distance: d, a: a, b: b };
                sift_down(&mut HEAP[..wanted]);
            }
        }
    }
    for i in 0..count {
        PARENT[i] = i;
        SIZE[i] = 1;
    }
    for pair in &HEAP[..kept] {
        join(pair.a, pair.b);
    }
    // the three largest sizes, largest first
    let mut top = [1u64; 3];
    for &size in &SIZE[..count] {
        if size > top[0] {
            top = [size, top[0], top[1]];
        } else if size > top[1] {
            top = [top[0], size, top[1]];
        } else if size > top[2] {
            top[2] = size;
        }
    }
    answer(top[0] * top[1] * top[2]);
    answer(last_link(count));
    0
}
