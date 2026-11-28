struct Point { int x; int y; };
struct Rect { struct Point tl; struct Point br; char name[8]; };
struct Node { int val; struct Node *next; };
struct Point origin;
struct Node nodes[4];

int area(struct Rect *r) { return (r->br.x - r->tl.x) * (r->br.y - r->tl.y); }
int sum(struct Node *n) { int s = 0; while (n) { s += n->val; n = n->next; } return s; }
void bump(struct Point *p) { p->x++; p->y += 10; }

int main() {
    struct Point p; p.x = 3; p.y = 4;
    struct Point *pp = &p; pp->x = pp->x * 10;
    printf("p = (%d, %d)\n", p.x, p.y);
    bump(&p); bump(pp);
    printf("bumped = (%d, %d)\n", p.x, p.y);

    struct Rect r; r.tl.x = 1; r.tl.y = 2; r.br.x = 11; r.br.y = 7;
    strcpy(r.name, "box");
    printf("%s area=%d slots=%d\n", r.name, area(&r), sizeof(struct Rect));

    for (int i = 0; i < 4; i++) { nodes[i].val = (i + 1) * 10; if (i < 3) nodes[i].next = &nodes[i + 1]; }
    printf("sum=%d\n", sum(&nodes[0]));
    printf("second via chain: %d\n", nodes[0].next->next->val);

    struct Point pts[3];
    for (int i = 0; i < 3; i++) { pts[i].x = i; pts[i].y = i * i; }
    struct Point *q = pts;
    printf("pts: %d %d %d\n", pts[2].x, pts[2].y, q[1].y);

    origin.x = 9; origin.y = -9;
    printf("[%5d][%-5d][%05d][%x][%X][%c][%s][%8s][%-4s][%%][%u]\n", 42, 42, 42, 255, 255, 65, "hi", "right", "l", 7);
    printf("neg: %d %05d\n", -7, -42);
    printf("no args\n");
    int n = printf("count me\n");
    printf("printed %d chars; sizeof(int)=%d sizeof(origin)=%d\n", n, sizeof(int), sizeof(origin));
    return sizeof(struct Point);
}
