typedef struct objc_class *Class;
@interface NSObject { Class isa; }
+ (id)alloc;
- (id)init;
@end
extern int puts(const char *);

@interface Greeter : NSObject { int count; }
- (void)greet;
- (int)add:(int)a to:(int)b;
+ (int)answer;
@end

@implementation Greeter
- (void)greet { count += 1; puts("Bonjour depuis Objective-C, execute par ipart"); }
- (int)add:(int)a to:(int)b { return a + b + count; }
+ (int)answer { return 41; }
@end

int main(void) {
    Greeter *g = [[Greeter alloc] init];
    [g greet];
    return [g add:[Greeter answer] to:0];   /* 41 + 0 + count(1) = 42 */
}
