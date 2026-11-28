int printf(char *fmt, ...);
enum { RED, GREEN, BLUE };
char *name(int c) {
  switch (c) {
    case RED: return "red";
    case GREEN: return "green";
    default: return "other";
  }
}
int fall(int n) {
  int r = 0;
  switch (n) {
    case 1: r += 1;
    case 2: r += 10;
    case 3: r += 100; break;
    case -5: r = -5; break;
    case 100000: r = 7; break;
  }
  return r;
}
int main() {
  int i; int total = 0;
  for (i = 0; i < 6; i++) {
    switch (i % 3) {
      case 0: continue;
      case 1: total += 1; break;
      default: total += 10;
    }
    total += 1000;
  }
  printf("%d\n", total);
  for (i = -5; i <= 4; i++) printf("%d ", fall(i));
  printf("\n%d %d\n", fall(100000), fall(99));
  printf("%s %s %s\n", name(RED), name(GREEN), name(BLUE));
  switch (3) { case 3: switch (2) { case 2: printf("nested\n"); break; } printf("after\n"); }
  return 0;
}
