# Changelog - Cannelia Install

Todas as alterações notáveis neste projeto serão documentadas neste arquivo.

## [1.0.0] - 2026-12-07

### Lançamento Inicial (Cannelia Install)
- **Identidade e Interface**:
  - Aplicativo desktop híbrido em processo único com janela **GTK4 + WebKitGTK 6.0** (`1200x780`) e servidor HTTP local **Axum/Tokio** embutido.
  - Identidade visual **Cannelia Install** (`cannelia-install`, Application ID `com.cannelia.install`), ícone oficial estilo Papirus em paleta canela (`icon_cni.svg`) e ativação automática do campo de pesquisa ao digitar.
  - Interface focada em instalação e remoção simples de aplicativos APT e Flatpak, com catálogo resiliente (leitura em disco ou fallback embarcado via `include_str!`).
- **Segurança e Qualidade**:
  - Proteção ativa contra remoção acidental de pacotes essenciais e componentes de desktop (`assert_safe_apt_removal`).
  - Validação e sanitização de identificadores APT e Flatpak.
  - Suíte com 14 testes de integração cobrindo catálogo, validações de segurança e configurações.
- **Empacotamento Debian**:
  - Geração autônoma do pacote `cannelia-install_1.0.0_amd64.deb` via `build_deb.py`, com lançador `.desktop`, ícones Hicolor (`scalable` e `32x32`) e triggers `postinst`/`postrm`.
