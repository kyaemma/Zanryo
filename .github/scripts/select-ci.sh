#!/usr/bin/env bash
set -euo pipefail

event=$1
base=$2
head=$3
desktop=false
installer=false
hub_go=false
hub_renderer=false
hub_image=false

run_all() {
    desktop=true
    installer=true
    hub_go=true
    hub_renderer=true
    hub_image=true
}

classify() {
    [[ "$base" =~ ^[0-9a-f]{40}$ && "$head" =~ ^[0-9a-f]{40}$ ]] || return 1

    case "$event" in
        pull_request)
            # Compare the entire PR to its fork point, independently of base-branch changes.
            base=$(git merge-base --all "$base" "$head") || return 1
            # Multiple merge bases leave the PR scope ambiguous.
            [[ "$base" =~ ^[0-9a-f]{40}$ ]] || return 1
            ;;
        push) ;;
        *) return 1 ;;
    esac

    # Disable rename detection so moves across components count at both paths.
    git diff --no-renames --name-only -z "$base" "$head" -- > "$changed" || return 1

    local app_changed=false installer_changed=false hub_changed=false
    local file
    while IFS= read -r -d '' file; do
        case "$file" in
            README.md|CONTRIBUTING.md|docs/*|app/README.md|app/docs/*|hub/README.md|installer/README.md)
                ;;
            app/package.json|app/bun.lock|app/src-tauri/Cargo.*|app/src-tauri/tauri.conf.json|app/src-tauri/build.rs|app/src-tauri/icons/*|app/src-tauri/capabilities/*)
                app_changed=true
                desktop=true
                installer=true
                ;;
            app/src/*|app/static/*|app/tests/*|app/src-tauri/src/*|app/src-tauri/tests/*|app/bunfig.toml|app/svelte.config.js|app/tsconfig.json|app/vite.config.js)
                app_changed=true
                desktop=true
                ;;
            installer/*)
                installer_changed=true
                installer=true
                ;;
            hub/renderer/*)
                # The default Docker target (final) does not build the optional renderer.
                hub_changed=true
                hub_renderer=true
                ;;
            # Alert payload and its inputs (measurement, stored state, and runtime configuration).
            hub/Dockerfile|hub/.dockerignore|hub/internal/hub/alert*.go|hub/internal/hub/collector.go|hub/internal/hub/store.go|hub/internal/hub/server.go)
                hub_changed=true
                hub_go=true
                hub_renderer=true
                hub_image=true
                ;;
            hub/cmd/*|hub/internal/*|hub/go.mod|hub/go.sum|hub/compose*.yaml|hub/.env.example|hub/deploy/*)
                hub_changed=true
                hub_go=true
                hub_image=true
                ;;
            *)
                # Shared assets, licenses, workflows and unfamiliar paths.
                return 1
                ;;
        esac
    done < "$changed"

    if { $app_changed && $installer_changed; } ||
       { $hub_changed && { $app_changed || $installer_changed; }; }; then
        return 1
    fi
}

changed=$(mktemp)
trap 'rm -f -- "$changed"' EXIT
if ! classify; then
    echo 'CI complète (demande manuelle, périmètre transversal ou diff incertain).'
    run_all
elif ! { $desktop || $installer || $hub_go || $hub_renderer || $hub_image; }; then
    git diff --check "$base" "$head" --
fi

for check in desktop installer hub_go hub_renderer hub_image; do
    printf '%s=%s\n' "$check" "${!check}"
done | tee -a "$GITHUB_OUTPUT"
