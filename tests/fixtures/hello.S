.globl _main
.p2align 2
_main:
    mov x0, #1
    adr x1, msg
    mov x2, #13
    mov x16, #4
    svc #0x80
    mov x0, #0
    mov x16, #1
    svc #0x80
msg: .ascii "hello, iOS!\n\0"
