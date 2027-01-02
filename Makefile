# For packagers. Users can run ./install.sh for a per-user install instead.
PREFIX ?= /usr
DESTDIR ?=
CARGO ?= cargo
BUILD := build/fcitx5

.PHONY: all build install test tidy licenses clean

all: build

build:
	$(CARGO) build --release --locked -p prism-type -p prism-gui -p prism-fcitx
	cmake -S fcitx5 -B $(BUILD) -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=$(PREFIX) \
		-DPRISM_ADDON_DIR="$(ADDON_DIR)" -DPRISM_ADDON_CONF_DIR="$(ADDON_CONF_DIR)"
	cmake --build $(BUILD)

# Plain mkdir and install, so that BSD's install works too.
install:
	mkdir -p $(DESTDIR)$(PREFIX)/bin $(DESTDIR)$(PREFIX)/share/applications \
		$(DESTDIR)$(PREFIX)/share/licenses/prism-type
	install -m755 target/release/prism-type $(DESTDIR)$(PREFIX)/bin/prism-type
	install -m755 target/release/prism-type-gui $(DESTDIR)$(PREFIX)/bin/prism-type-gui
	DESTDIR=$(DESTDIR) cmake --install $(BUILD)
	sed "s|@BINDIR@|$(PREFIX)/bin|" packaging/prism-type.desktop.in > $(BUILD)/prism-type.desktop
	install -m644 $(BUILD)/prism-type.desktop $(DESTDIR)$(PREFIX)/share/applications/prism-type.desktop
	install -m644 LICENSE $(DESTDIR)$(PREFIX)/share/licenses/prism-type/LICENSE
	install -m644 data/LICENSE $(DESTDIR)$(PREFIX)/share/licenses/prism-type/DATA-LICENSE
	install -m644 packaging/THIRD-PARTY-LICENSES $(DESTDIR)$(PREFIX)/share/licenses/prism-type/THIRD-PARTY-LICENSES

test:
	$(CARGO) test --release --workspace
	$(CARGO) build --release -p prism-fcitx -p prism-type
	cmake -S fcitx5 -B build/fcitx5-test -DCMAKE_BUILD_TYPE=Release -DPRISM_BUILD_TESTS=ON
	cmake --build build/fcitx5-test
	cd build/fcitx5-test && ctest --output-on-failure

# Sorts and dedupes data/dict/*-extra.txt; run before every commit.
tidy:
	python3 -I scripts/tidy-extra.py

# Collects the licenses of the libraries; run after Cargo.lock changes.
licenses:
	python3 -I scripts/gen-licenses.py

clean:
	$(CARGO) clean
	rm -rf build
