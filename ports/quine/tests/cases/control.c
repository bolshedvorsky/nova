int printf(char *fmt, ...);
enum { A, B = 5, C };
int g = 10; char *msg = "global string"; int zero;
int main() {
  int i = 0; int total = 0;
  while (1) { i++; if (i == 3) continue; if (i > 8) break; total += i; }
  printf("%d %d\n", i, total);
  do { i--; } while (i > 0);
  printf("%d\n", i);
  for (int j = 0; j < 3; j++) for (int k = 0; k < 3; k++) { if (k == 2) break; printf("%d%d ", j, k); }
  printf("\n%d %d %d %d %d %s\n", A, B, C, g, zero, msg);
  printf("%d %s\n", (i, 4), 1 ? "yes" : "no");
  printf("%c %d %d\n", '\n' + 58, '\\', "a\tb"[1]);
  return 0;
}
