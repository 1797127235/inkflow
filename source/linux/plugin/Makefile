# Run from source/linux/. Track the actual system and local headers used by the plugin.
.DELETE_ON_ERROR:
FCITX_HEADERS ?= /usr/include/Fcitx5
includes = $(addprefix -I$(FCITX_HEADERS)/,Core Config Utils Module)
common = -std=c++20 -Wall -Wextra -O2 -MD -MP -MF $@.d
core = -Lbuild -linkflow_core -Wl,-z,origin,--enable-new-dtags,-rpath,'$$ORIGIN' -s
fcitx = -l:libFcitx5Core.so.7 -l:libFcitx5Config.so.6 -l:libFcitx5Utils.so.2

.PHONY: all force
all: build/libinkflow.so build/inkflow-lookup
ifneq ($(shell pkg-config --exists ibus-1.0 xkbcommon && echo yes),)
all: build/inkflow-ibus

build/inkflow-ibus: ibus/engine.cpp build/libinkflow_core.so plugin/Makefile build/compiler
	$(CXX) $(common) $$(pkg-config --cflags ibus-1.0 xkbcommon) $< -o $@ $(core) $$(pkg-config --libs ibus-1.0 xkbcommon)
else
all:
	@echo "Skipping IBus (install libibus-1.0-dev and libxkbcommon-dev)" >&2
	@rm -f build/inkflow-ibus
endif

build/compiler: force
	@{ echo "$(CXX) $(FCITX_HEADERS)"; $(CXX) --version; } > $@.tmp
	@if cmp -s $@.tmp $@; then rm $@.tmp; else mv $@.tmp $@; fi

build/libinkflow.so: plugin/inkflow.cpp build/libinkflow_core.so plugin/Makefile build/compiler
	$(CXX) $(common) -fPIC -shared -fvisibility=hidden -Wl,-z,defs $(includes) $< -o $@ $(core) $(fcitx)

build/inkflow-lookup: plugin/lookup.cpp build/libinkflow_core.so plugin/Makefile build/compiler
	$(CXX) $(common) $< -o $@ $(core)

-include build/libinkflow.so.d build/inkflow-lookup.d build/inkflow-ibus.d
