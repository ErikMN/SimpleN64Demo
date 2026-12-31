# Print colors:
RED=\033[0;31m
LIGHT_RED=\033[1;31m
GREEN=\033[0;32m
BLUE=\033[0;34m
PURPLE=\033[0;35m
CYAN=\033[0;36m
YELLOW=\033[1;33m
NC=\033[0m # No color
ECHO := echo -e

# Escape spaces in paths used as Make prerequisites and shell arguments.
empty :=
space := $(empty) $(empty)
escape_spaces = $(subst $(space),\ ,$(1))

BINDIR = $(call escape_spaces,$(N64_TOOLCHAIN))/tools/bin

# Compiler, linker and binary tools:
CC = $(BINDIR)/mips64-elf-gcc
LD = $(BINDIR)/mips64-elf-ld
N64ROM = $(BINDIR)/n64rom
IPL3 = $(BINDIR)/boot.6102
PIFDATA = $(BINDIR)/pifdata.bin

# Library path:
LIB = $(ROOT)/usr/lib
LPR = $(LIB)/PR
NUSYSINCDIR  = $(call escape_spaces,$(N64KITDIR))/nusys/include
NUSYSLIBDIR  = $(call escape_spaces,$(N64KITDIR))/nusys/lib

# Include path:
INC = $(ROOT)/usr/include

# GCC option flags:
GCCFLAG = -c -I"$(INC)" -D_MIPS_SZLONG=32 -D_MIPS_SZINT=32 -D_LANGUAGE_C \
					-D_ULTRA64 -D__EXTENSIONS__ -mabi=32 -march=vr4300 -mtune=vr4300

# FINAL = YES
ifeq ($(FINAL), YES)
	OPTIMIZER = -O2
	DEBUG_SYMBOLS ?= NO
	LCDEFS = -DNDEBUG -D_FINALROM -DF3DEX_GBI_2
	N64LIB = -lnusys -lgultra_rom
else
	OPTIMIZER =
	DEBUG_SYMBOLS ?= YES
	LCDEFS = -DDEBUG -DF3DEX_GBI_2
	N64LIB = -lnusys_d -lgultra_d
endif
ifeq ($(DEBUG_SYMBOLS), YES)
	OPTIMIZER += -g3
endif

# The app name:
NAME = SimpleN64DemoNusys
APP = $(NAME).out
TARGETS = $(NAME).n64

HFILES = $(wildcard *.h)

CODEFILES = main.c \
						game.c \
						graphic.c

# Note: don't remove the nusys.o
CODEOBJECTS = $(CODEFILES:.c=.o) $(NUSYSLIBDIR)/nusys.o

DATAFILES =
DATAOBJECTS = $(DATAFILES:.c=.o)

CODESEGMENT = codesegment.o

OBJECTS = $(CODESEGMENT) $(DATAOBJECTS)

# Compiler and linker flags:
LCINCS = -I. -I$(NUSYSINCDIR) -I"$(INC)/PR"
LCOPTS = -G 0
LDFLAGS = $(MKDEPOPT) -L"$(LIB)" -L$(NUSYSLIBDIR) $(N64LIB) -L"$(GCCDIR)/mipse/lib" -lkmc
CFLAGS = $(LCDEFS) $(LCINCS) $(LCOPTS) $(GCCFLAG) $(OPTIMIZER)

.PHONY: all
all: $(TARGETS)

$(CODEFILES:.c=.o): $(HFILES) $(NUSYSINCDIR)/nusys.h

# Make the codesegment:
$(CODESEGMENT): $(CODEOBJECTS)
	@$(ECHO) "${CYAN}*** Linking codesegment from ${LIGHT_RED}$(CODEOBJECTS)${NC}"
	$(LD) -o $(CODESEGMENT) -r $(CODEOBJECTS) $(LDFLAGS)

# Make the ROM file:
$(TARGETS) $(APP) &: spec $(NUSYSINCDIR)/nusys.h $(OBJECTS) $(N64ROM) $(IPL3)
	@$(ECHO) "${PURPLE}*** Making ROM${NC}"
	$(N64ROM) build -s 9 -r $(TARGETS) -e $(APP) spec -I$(NUSYSINCDIR)
	@$(ECHO) "\e[32m*** Done! Output: ${YELLOW}$(TARGETS)\e[0m"

# Run using CEN64:
.PHONY: run2
run2: $(TARGETS)
	@cen64 -multithread -noaudio $(PIFDATA) $(TARGETS)

# Run using gopher64:
.PHONY: run
run: $(TARGETS)
	@$(BINDIR)/gopher64 $(TARGETS)

# Debug using CEN64:
.PHONY: debug
debug: $(TARGETS) $(APP)
	@cen64 -debug localhost:8080 $(PIFDATA) $(TARGETS)

.PHONY: cppcheck
cppcheck:
	@$(ECHO) "${PURPLE}*** Static code analysis${NC}"
	@cppcheck $(shell find . -name "*.[ch]") \
		--verbose --enable=all -DDEBUG=1 \
		--suppress=missingIncludeSystem \
		--suppress=unknownMacro \
		--suppress=unusedFunction

.PHONY: indent
indent:
	@$(ECHO) "${PURPLE}*** Formatting code${NC}"
	@CONTAINER_RUNTIME="$(CONTAINER_RUNTIME)" ../tools/docker-clang-format.sh \
		$(addprefix SimpleN64DemoNusys/,$(wildcard *.c *.h))

.PHONY: vars
vars:
	@echo "${YELLOW}*** Debug info${NC}"
	@echo "CC:" $(CC)
	@echo "ROOT:" $(ROOT)
	@echo "N64_TOOLCHAIN:" $(N64_TOOLCHAIN)
	@echo "N64KITDIR:" $(N64KITDIR)
	@echo "N64LIB:" $(N64LIB)
	@echo "MKDEPOPT:" $(MKDEPOPT)
	@echo "N64ROM:" $(N64ROM)
	@echo "CFLAGS:" $(CFLAGS)
	@echo "LDFLAGS:" $(LDFLAGS)
	@echo "LCINCS: " $(LCINCS)
	@echo "LCOPTS: " $(LCOPTS)
	@echo "OBJECTS:" $(OBJECTS)
	@echo "CODEOBJECTS:" $(CODEOBJECTS)
	@echo "DATAOBJECTS:" $(DATAOBJECTS)
	@echo "LCDEFS:" $(LCDEFS)

.PHONY: clean
clean:
	@$(ECHO) "${RED}*** Clean build${NC}"
	$(RM) $(APP) $(TARGETS) $(CODEFILES:.c=.o) $(OBJECTS)
