# Handoff: Cannelia Install (v1.0.0)

## Estado atual
- **Versão:** `1.0.0` (`Cargo.toml` — pacote `cannelia-install`).
- **Arquitetura:** aplicativo desktop híbrido em processo único combinando shell nativo **GTK4 + WebKitGTK 6.0** com servidor HTTP local **Axum/Tokio** embutido.
- **Interface (`dist/`):** o diretório `dist/` contém o bundle web pré-compilado (JS/CSS, ícones e `dist/data/catalog.json`). O código-fonte original do frontend não é mantido neste repositório.
- **Empacotamento:** `build_deb.py` compila o binário release e gera `cannelia-install_1.0.0_amd64.deb` utilizando a toolchain Rust do ambiente local.
- **Testes:** 14 testes de integração passando nas 3 suítes padrão em `tests/` (`basic.rs`, `list_and_safety.rs` e `security_validation.rs`), além da suíte de estresse `tests/stress_1m.rs` (1 milhão de requisições HTTP/API e validações de segurança).
- **CI:** pipeline configurada em `.github/workflows/rust.yml` (`cargo build --release`, `cargo test`, `cargo clippy -- -D warnings` e `cargo fmt --check`).

## Arquitetura

### Estrutura do Projeto
- `src/main.rs` — ponto de entrada da aplicação: localiza `dist/` (`find_dist_dir()`), inicia a thread do runtime Tokio com o servidor Axum em `127.0.0.1:0` e abre a janela GTK4 (`ApplicationWindow` `1200x780`, não redimensionável, ID `com.cannelia.install`) carregando `http://127.0.0.1:<port>/index.html` no `webkit6::WebView`.
- `src/web_server.rs` — roteador Axum (`create_router`) com os endpoints `/api/*` e fallback estático via `tower_http::services::ServeDir` para `dist/`:
  - `GET`: `/api/installed`, `/api/updates`, `/api/history`, `/api/repositories`, `/api/gpg-keys`, `/api/depends`, `/api/search`.
  - `POST`: `/api/install`, `/api/uninstall`, `/api/launch`, `/api/batch`, `/api/update-all`, `/api/cleanup`, `/api/repository-add`, `/api/repository-remove`, `/api/install-deb`, `/api/reinstall`, `/api/simulate-remove`, `/api/gpg-import`, `/api/gpg-remove`, `/api/snapshot`.
- `src/backend.rs` — lógica de sistema e segurança:
  - `load_catalog()` — carrega o catálogo do disco (`/usr/share/cannelia-install/data/catalog.json` ou `dist/data/catalog.json`) ou utiliza o fallback embutido via `include_str!("../dist/data/catalog.json")`.
  - `installed_ids()`, `apt_inventory()`, `appimage_inventory()` — inventário de pacotes APT, Flatpak e AppImages locais.
  - `run_install()`, `run_uninstall()`, `run_launch()` — validação de IDs (`valid_apt_id`, `valid_flatpak_id`) e execução de comandos APT/Flatpak.
  - `assert_safe_apt_removal()` — bloqueio preventivo contra remoção de pacotes essenciais e componentes de desktop.
  - `count_updates()`, `flathub_user_remote_available()` — verificação de atualizações e disponibilidade do remoto Flathub.
  - `load_settings()`, `save_settings()`, `log_history()`, `desktop_notify()` — preferências em `$XDG_CONFIG_HOME/cannelia-install/settings.json` (fallback `~/.config/cannelia-install/settings.json`), histórico em `~/.local/share/cannelia-install/history.log` e notificações desktop.
- `src/lib.rs` — expõe os módulos `backend` e `web_server`.
- `build_deb.py` — gera o pacote `cannelia-install_1.0.0_amd64.deb` com binário `/usr/bin/cannelia-install`, assets em `/usr/share/cannelia-install/dist`, lançador `.desktop`, ícones Hicolor (`scalable` e `32x32`) e scripts `postinst`/`postrm`.

### Testes
- `tests/basic.rs` — 9 testes cobrindo carregamento de catálogo, detecção de Flatpak, contagem de atualizações, persistência de configurações, inventário de instalados, validação de IDs, remoto Flathub, inventário AppImage e checagem vazia de remoção APT.
- `tests/list_and_safety.rs` — 2 testes cobrindo bloqueio de remoção de pacotes críticos (`assert_safe_apt_removal`) e integridade do catálogo (`load_catalog`).
- `tests/security_validation.rs` — 3 testes cobrindo sanitização contra command injection, proteção de pacotes essenciais e padrões de path traversal em nomes GPG.
- `tests/stress_1m.rs` — suíte de teste de estresse de longa duração (1M de operações/requisições contra o backend e o servidor HTTP Axum).
