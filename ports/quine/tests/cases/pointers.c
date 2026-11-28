int printf(char *fmt, ...);
void *calloc(long n, long m);
long strlen(char *s);
struct Node { int val; struct Node *next; };
struct Pair { char c; long l; int arr[3]; };
int sum(int *a, int n) { int s = 0; int i; for (i = 0; i < n; i++) s += a[i]; return s; }
void swap(int *a, int *b) { int t = *a; *a = *b; *b = t; }
int main() {
  int a[5]; int i; int m[3][4]; char *s = "hello, world"; char *p;
  struct Node *head = 0; struct Node *n; struct Pair pr;
  for (i = 0; i < 5; i++) a[i] = i * i;
  printf("%d\n", sum(a, 5));
  swap(&a[1], &a[4]);
  printf("%d %d\n", a[1], a[4]);
  for (i = 0; i < 12; i++) m[i / 4][i % 4] = i;
  printf("%d %d %d\n", m[0][0], m[1][2], m[2][3]);
  p = s; while (*p) p++;
  printf("%ld %ld\n", p - s, strlen(s));
  for (i = 0; i < 4; i++) { n = calloc(1, sizeof(struct Node)); n->val = i; n->next = head; head = n; }
  for (n = head; n; n = n->next) printf("%d ", n->val);
  printf("\n%ld %ld\n", sizeof(struct Pair), sizeof(m));
  pr.c = 'x'; pr.l = 1234567890123; pr.arr[2] = 9;
  printf("%c %ld %d\n", pr.c, pr.l, pr.arr[2]);
  p = s; printf("%c%c\n", *p++, *p++);
  i = 5; i += 3; i <<= 2; i %= 7; printf("%d\n", i);
  return 0;
}
