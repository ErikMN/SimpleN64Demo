# Runs before the program's BOOT entry point.
# Clears the BOOT segment's uninitialized data, sets the stack pointer, and jumps to the program.

    .text
    .set noreorder
    .globl _start
    .ent _start
_start:
    # NOTE: Clear only the BOOT segment's BSS. The linker checks word alignment.
    # Skip the loop when start equals end so an empty BSS does not write a word.
    lui   $t0, %hi(_BootBssStart)
    addiu $t0, $t0, %lo(_BootBssStart)
    lui   $t1, %hi(_BootBssEnd)
    addiu $t1, $t1, %lo(_BootBssEnd)
    beq   $t0, $t1, 2f
    nop
1:
    sw    $zero, 0($t0)
    addiu $t0, $t0, 4
    bne   $t0, $t1, 1b
    nop
2:
    lui   $sp, %hi(_BootStack)
    addiu $sp, $sp, %lo(_BootStack)
    lui   $t9, %hi(_BootEntry)
    addiu $t9, $t9, %lo(_BootEntry)
    jr    $t9
    nop
    .end _start
