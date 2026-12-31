# Nintendo 64 demo using libultra

DEMO_DIR = SimpleN64Demo
APP = $(DEMO_DIR)

# Spaces or wildcards in APP could make clean remove unrelated files.
# A single quote would end the quoted name in the shell command below.
ifneq ($(findstring ',$(APP)),)
  $(error APP cannot contain single quotes)
endif

valid_app := $(shell case '$(APP)' in \
  (''|-*) echo no ;; \
  (*[!A-Za-z0-9_.-]*) echo no ;; \
  (*) echo yes ;; \
esac)
ifneq ($(valid_app),yes)
  $(error Use letters, digits, dots, underscores or hyphens in APP, with no leading hyphen)
endif

ROM := $(APP).n64
ELF := $(APP).out

# Make splits prerequisites at spaces even inside quotes.
empty :=
space := $(empty) $(empty)
escape_spaces = $(subst $(space),\ ,$(1))

BINDIR = $(call escape_spaces,$(N64_TOOLCHAIN))/tools/bin
CC = $(BINDIR)/mips64-elf-gcc
LD = $(BINDIR)/mips64-elf-ld
N64ROM = $(BINDIR)/n64rom

# The ROM contains IPL3. CEN64 loads the PIF boot ROM separately.
IPL3 = $(BINDIR)/boot.6102
PIFDATA = $(BINDIR)/pifdata.bin

#==============================================================================#
# Compiler and linker settings

# Select F3DEX2 graphics commands and tell the SDK that int and long are 32 bits.
N64_CPPFLAGS = -I. -I"$(ROOT)/usr/include" -DF3DEX_GBI_2 -D_LANGUAGE_C -D_ULTRA64 -D__EXTENSIONS__ \
               -D_MIPS_SZLONG=32 -D_MIPS_SZINT=32

# Target the VR4300 with the SDK's 32-bit O32 ABI.
# Use -G 0 to disable small-data addressing because startup never sets $gp.
CFLAGS = -G 0 -mabi=32 -march=vr4300 -mtune=vr4300

FINAL ?= NO
ifeq ($(FINAL),YES)
  N64_CPPFLAGS += -DNDEBUG -D_FINALROM
  CFLAGS += -O2
  DEBUG_SYMBOLS ?= NO
else
  N64_CPPFLAGS += -DDEBUG
  DEBUG_SYMBOLS ?= YES
endif

ifeq ($(DEBUG_SYMBOLS),YES)
  CFLAGS += -g3
endif

# Keep the SDK settings even when the caller passes CPPFLAGS to Make.
override CPPFLAGS += $(N64_CPPFLAGS)

# The plain libultra demo uses the ROM library in both build modes.
LDFLAGS = -L"$(ROOT)/usr/lib" -L"$(GCCDIR)/mipse/lib"
LDLIBS = -lgultra_rom -lkmc

#==============================================================================#
# ROM layout and build rules

# The spec puts codesegment.o in BOOT and each data object in its own segment.
CODE_SOURCES = main.c dram_stack.c rdp_output.c controller.c hud.c
DATA_SOURCES = static.c cfb.c rsp_cfb.c zbuffer.c
CODE_OBJECTS = $(CODE_SOURCES:.c=.o)
DATA_OBJECTS = $(DATA_SOURCES:.c=.o)
HEADERS = $(wildcard *.h)

CODE_SEGMENT = codesegment.o

.PHONY: all
all: $(ROM) $(ELF)

# When the saved flags differ, .PHONY forces Make to rewrite .build-flags.
# Its new timestamp tells Make to recompile all local sources.
export BUILD_FLAGS := $(CC) $(CFLAGS) $(CPPFLAGS) $(LD) $(LDFLAGS) $(LDLIBS)
ifneq ($(BUILD_FLAGS),$(file <.build-flags))
.PHONY: .build-flags
endif

.build-flags:
	@printf '%s\n' "$$BUILD_FLAGS" > $@

$(CODE_OBJECTS) $(DATA_OBJECTS): $(HEADERS) Makefile .build-flags

# ld -r combines the demo and SDK code into a relocatable object.
# n64rom assigns its final address when linking the BOOT segment.
$(CODE_SEGMENT): $(CODE_OBJECTS)
	@printf '\033[36m%s\033[0m\n' "Linking $(CODE_SEGMENT)"
	$(LD) -o $@ -r $(CODE_OBJECTS) $(LDFLAGS) $(LDLIBS)

# &: tells Make that one n64rom call produces both the ROM and the debugger ELF.
# -s 9 sets the minimum ROM size to 9 megabits.
$(ROM) $(ELF) &: spec static.h $(CODE_SEGMENT) $(DATA_OBJECTS) $(N64ROM) $(IPL3)
	@printf '\033[36m%s\033[0m\n' "Building $(ROM)"
	$(N64ROM) build -s 9 -r $(ROM) -e $(ELF) spec
	@printf '\033[32m%s\033[0m\n' "Built $(ROM)"

#==============================================================================#
# Emulators and debugging

.PHONY: run run-cen64 debug
run: $(ROM)
	@$(BINDIR)/gopher64 $(ROM)

run-cen64: $(ROM)
	@cen64 -multithread -noaudio $(PIFDATA) $(ROM)

debug: $(ROM) $(ELF)
	@cen64 -debug localhost:8080 $(PIFDATA) $(ROM)

#==============================================================================#
# Maintenance and help

.PHONY: cppcheck indent
cppcheck:
	@cppcheck $(CODE_SOURCES) $(DATA_SOURCES) $(HEADERS) \
	  --verbose --enable=all -DDEBUG=1 \
	  --suppress=missingIncludeSystem \
	  --suppress=unknownMacro \
	  --suppress=unusedFunction

# The formatter runs from the repository root.
indent:
	@CONTAINER_RUNTIME="$(CONTAINER_RUNTIME)" ../tools/docker-clang-format.sh \
	  $(addprefix $(DEMO_DIR)/,$(wildcard *.c *.h))

.PHONY: vars
vars:
	@printf '%s\n' 'CC: $(CC)' 'ROOT: $(ROOT)' 'N64_TOOLCHAIN: $(N64_TOOLCHAIN)' \
	  'FINAL: $(FINAL)' 'DEBUG_SYMBOLS: $(DEBUG_SYMBOLS)' 'N64ROM: $(N64ROM)' \
	  'CPPFLAGS: $(CPPFLAGS)' 'CFLAGS: $(CFLAGS)' \
	  'LDFLAGS: $(LDFLAGS)' 'LDLIBS: $(LDLIBS)'

.PHONY: clean
clean:
	$(RM) $(ROM) $(ELF) $(CODE_OBJECTS) $(DATA_OBJECTS) $(CODE_SEGMENT) .build-flags

.PHONY: help
help:
	@printf '%s\n' \
	  'all        Build the demo ROM and ELF (default)' \
	  'clean      Remove build artifacts' \
	  'run        Build and run in Gopher64' \
	  'run-cen64  Build and run in CEN64' \
	  'debug      Build and start the CEN64 debugger' \
	  'cppcheck   Run static code analysis' \
	  'indent     Format the demo source files' \
	  'vars       Show the active build settings' \
	  '' \
	  'make                              Build with debug symbols' \
	  'make DEBUG_SYMBOLS=NO             Omit debug symbols' \
	  'make FINAL=YES                    Optimize for release' \
	  'make FINAL=YES DEBUG_SYMBOLS=YES  Optimize and keep debug symbols' \
	  'make -B                           Force a full rebuild'
