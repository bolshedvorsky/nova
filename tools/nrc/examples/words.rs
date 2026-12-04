// Count the words of a sentence: String, Vec, closures, iterator chains and println!.
#![no_main]

extern "C" {
    fn putchar(c: i32) -> i32;
}

struct Count {
    word: String,
    seen: u32,
}

unsafe fn add(counts: &mut Vec<Count>, word: &str) {
    let found = counts.iter().position(|c| c.word == word);
    match found {
        Some(i) => counts[i].seen += 1,
        None => counts.push(Count { word: String::from(word), seen: 1 }),
    }
}

unsafe fn run() {
    let text = "to be or not to be that is the question ";
    let mut counts: Vec<Count> = Vec::new();
    let mut start = 0;
    for (i, b) in text.bytes().enumerate() {
        if b == b' ' {
            add(&mut counts, &text[start..i]);
            start = i + 1;
        }
    }
    let total: u32 = counts.iter().map(|c| c.seen).sum();
    println!("{total} words, {} different", counts.len());
    for c in counts.iter().filter(|c| c.seen > 1) {
        println!("{:>4} x {}", c.word, c.seen);
    }
    let longest = counts.iter().map(|c| c.word.len()).max();
    println!("longest: {longest:?}");
    let initials: Vec<u8> = counts.iter().map(|c| c.word.as_bytes()[0]).take(5).collect();
    println!("initials: {initials:?}");
}

#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    run();
    0
}
