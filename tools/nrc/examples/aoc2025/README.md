# Advent of Code 2025 with nrc

Solutions written in the nrc subset (see `docs/NRC.md`), to find out what the compiler still lacks. Puzzle texts and personal
inputs are not stored here (Advent of Code asks not to republish them; `*.input` is ignored). Each `dayNN.sample` is our own
test input; `make test-nrc` runs the solution on it, built by rustc and by nrc, and compares the results.

    nrc /usr/src/nrc/examples/aoc2025/day01.rs -o /tmp/day01.efi      # on Nova
    /tmp/day01.efi my-input.txt                                       # default: input.txt

`lib/input.rs` holds what they share: the whole input file as a `&[u8]`, and number output.

To use your own input, save it as `dayNN.input` here before `scripts/make-disk.sh`, which copies it to the Nova disk.

| Day | Part | Solved | What nrc lacked |
|---|---|---|---|
| 1 | 1, 2 | yes | `fgetc` in the runtime (added). No `&str`, `std::fs` or iterators: the input is read byte by byte through libc calls. nrc accepted a `u8` pattern on an `i32` value, which rustc rejects (weak type checking). Part 2 needed nothing new |
| 2 | 1, 2 | yes | nothing new: `u64`, `for` over a range and match guards were enough |
| 3 | 1, 2 | yes | nothing new: a stack array passed as a slice, `for` over a range and a match guard worked |
| 4 | 1, 2 | yes | nothing new: a `static mut` grid and byte patterns worked. nrc has no 2D iteration helpers, so the grid is one flat array |
| 5 | 1, 2 | yes | a `static` array of structs could not be initialised (`Range { lo: 0, hi: 0 }`): all-zero struct initialisers now work |
| 6 | 1, 2 | yes | `len()` failed through a `&&[u8]` (a `for` over a slice of slices), and indexing it was silently wrong: both fixed |
| 7 | 1, 2 | yes | nothing new: copying and refilling stack arrays and `match` guards on an array element worked |
| 8 | 1, 2 | yes | nothing new: structs by reference, `&mut` slices of a `static` array, tuples and array reassignment all worked |
| 9 | 1, 2 | yes | nothing new |
| 10 | 1, 2 | yes | nothing new: a struct holding an array, passed by reference, and bit operations on `u32` worked |
| 11 | 1, 2 | yes | a byte string in a variable lost its length, so it could not be passed as `&[u8]`: fixed (references to arrays now become slices) |
| 12 | 1 | yes | nothing new: structs holding arrays, passed by value and by reference, in a recursive search |

After days 1-4, nrc gained `for` over arrays and slices, `core::slice::from_raw_parts` and lifetimes, so the solutions now
read the input into a slice instead of calling `fgetc` byte by byte.
