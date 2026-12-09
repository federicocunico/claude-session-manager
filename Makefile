# Claude Session Manager: build locali, installer, controlli e stato di CI/release su GitHub.
# GNU make 3.81+, da Git Bash o MSYS2 su Windows. `make help` elenca i target.

SHELL := bash
.DEFAULT_GOAL := help

APP        := app
BUNDLE     := target/release/bundle/nsis
INSTALLERS := installers
TAURI      := cd $(APP) && npx tauri

# Versione delle build locali: quella dei manifest (Cargo.toml [workspace.package]).
# Si può forzare senza toccare i file: make installer APP_VERSION=0.2.0
APP_VERSION ?= $(shell sed -n '/^\[workspace.package\]/,/^\[/s/^version *= *"\(.*\)"/\1/p' Cargo.toml)
VERSION_ARG := --config '{"version":"$(APP_VERSION)"}'

.PHONY: help deps hook dev build installer check test fmt clean \
        ci-status ci-watch ci-logs release-status release

help: ## Mostra questo aiuto
	@echo "Versione: $(APP_VERSION)"
	@grep -E '^[a-zA-Z_-]+:.*?## ' $(MAKEFILE_LIST) | \
	  awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-16s\033[0m %s\n", $$1, $$2}'

# ---------------------------------------------------------------- setup

$(APP)/node_modules/.package-lock.json: $(APP)/package-lock.json
	cd $(APP) && npm ci

deps: $(APP)/node_modules/.package-lock.json ## Dipendenze npm (npm ci, solo se il lockfile è cambiato)

hook: ## Compila csm-hook (debug), che l'app cerca accanto al proprio exe
	cargo build -p csm-hook

# ---------------------------------------------------------------- build

dev: deps hook ## App in sviluppo con hot reload (DATA=cartella per non toccare i dati reali)
	$(if $(DATA),CSM_DATA_DIR="$(DATA)") $(TAURI) dev

build: deps ## Build release dell'app senza installer (target/release/csm.exe)
	$(TAURI) build --no-bundle $(VERSION_ARG)

installer: deps ## Installer NSIS con csm-hook incluso, copiato in installers/
	rm -rf $(BUNDLE)
	cd $(APP) && node scripts/stage-hook.mjs
	$(TAURI) build --bundles nsis --config src-tauri/tauri.bundle.json $(VERSION_ARG)
	@rm -rf $(INSTALLERS) && mkdir -p $(INSTALLERS)
	@for f in $(BUNDLE)/*-setup.exe; do cp "$$f" "$(INSTALLERS)/$$(basename "$$f" | tr -d ' ')"; done
	@cd $(INSTALLERS) && for f in *-setup.exe; do sha256sum "$$f" > "$$f.sha256"; done
	@echo "Installer in $(INSTALLERS)/:"; ls -1 $(INSTALLERS)

# ---------------------------------------------------------------- controlli (gli stessi della CI)

check: deps ## Tutti i controlli della CI: build UI, svelte-check, fmt, clippy, test
	cd $(APP) && npm run build && npm run check
	cargo fmt --all -- --check
	cargo clippy --workspace --all-targets -- -D warnings
	cargo test --workspace
	node --test $(APP)/scripts/*.test.mjs

test: ## Solo i test (Rust e script)
	cargo test --workspace
	node --test $(APP)/scripts/*.test.mjs

fmt: ## Formatta il codice Rust
	cargo fmt --all

clean: ## Rimuove build e installers/ (tiene node_modules)
	rm -rf target $(APP)/dist $(APP)/src-tauri/binaries $(INSTALLERS)

# ---------------------------------------------------------------- GitHub

BRANCH ?= $(shell git rev-parse --abbrev-ref HEAD)

ci-status: ## Ultime esecuzioni di CI e Release su GitHub
	@gh run list --workflow ci.yml --limit 5
	@echo
	@gh run list --workflow release.yml --limit 3

ci-watch: ## Segue l'ultima CI del branch corrente fino alla fine (fallisce se fallisce la CI)
	@id=$$(gh run list --workflow ci.yml --branch $(BRANCH) --limit 1 --json databaseId --jq '.[0].databaseId'); \
	  test -n "$$id" || { echo "Nessuna CI per $(BRANCH)"; exit 1; }; \
	  gh run watch $$id --exit-status

ci-logs: ## Log dei passi falliti dell'ultima CI del branch corrente
	@id=$$(gh run list --workflow ci.yml --branch $(BRANCH) --limit 1 --json databaseId --jq '.[0].databaseId'); \
	  gh run view $$id --log-failed

release-status: ## Ultima release su GitHub e i suoi file
	@gh release view --json tagName,isDraft,isPrerelease,publishedAt,assets \
	  --jq '"\(.tagName)  draft=\(.isDraft) prerelease=\(.isPrerelease)  \(.publishedAt)", (.assets[] | "  \(.name)")'

release: ## Crea e pusha il tag: make release VERSION=0.2.0 (la CI compila e pubblica l'installer)
	@test -n "$(VERSION)" || { echo "Uso: make release VERSION=X.Y.Z[-N]"; exit 1; }
	@test -z "$$(git status --porcelain)" || { echo "Working tree non pulito"; exit 1; }
	@test "$(BRANCH)" = main || { echo "Release solo da main (sei su $(BRANCH))"; exit 1; }
	git fetch origin main --quiet
	@test "$$(git rev-parse HEAD)" = "$$(git rev-parse origin/main)" || { echo "HEAD non è origin/main: fai push o pull"; exit 1; }
	node -e "import('./$(APP)/scripts/stamp-version.mjs').then(m => m.parseTag(process.argv[1]))" v$(VERSION)
	git tag -a v$(VERSION) -m "Claude Session Manager v$(VERSION)"
	git push origin v$(VERSION)
	@sleep 5; id=$$(gh run list --workflow release.yml --limit 1 --json databaseId --jq '.[0].databaseId'); \
	  echo "Release in corso: gh run watch $$id"
