# Cannelia Install

Gerenciador e instalador avançado de aplicativos para Linux Mint e distribuições Debian/Ubuntu-like, desenvolvido com alta performance utilizando GTK4, WebKit6 e Axum.

Para mais detalhes sobre a concepção e arquitetura do projeto, consulte o arquivo [ABOUT.md](ABOUT.md).

## Destaques da Versão 1.0
- **Interface Gráfica Refinada**: Experiência visual nativa com layout de proporção fixa, carrosséis em destaque, grid de categorias e modais completos.
- **Backend Integrado de Alta Performance**: Servidor local em Axum/Tokio incorporado no mesmo processo do executável, dispensando daemons externos e dependências de runtime Python/Node.
- **Catálogo Resiliente**: Busca catálogo no sistema de arquivos ou utiliza o catálogo JSON embarcado diretamente no binário (`include_str!`).
- **Segurança APT Reforçada**: Verificação e bloqueio preventivo de componentes essenciais e pacotes base do sistema antes de qualquer remoção (`assert_safe_apt_removal`).
- **Gerenciamento Simples e Direto**:
  - Suporte híbrido a aplicativos **APT** e **Flatpak**.
  - Busca instantânea ativada automaticamente ao digitar no aplicativo.
  - Operações em lote (instalação e remoção sequencial protegida com uma única autorização por lote).
  - Detalhes do aplicativo, dependências, execução direta e notificações desktop via `notify-send`.
  - Preferências configuráveis e exportação/importação de listas de backup.
  - Inventário e execução de AppImages locais.

## Compilação e Desenvolvimento

### Pré-requisitos
- Toolchain Rust (edição 2021)
- Bibliotecas de desenvolvimento GTK4 e WebKitGTK 6.0 (`libgtk-4-dev`, `libwebkitgtk-6.0-dev`)

### Compilando em modo Debug
```bash
cargo build
```

### Executando os Testes
```bash
cargo test
```

### Verificação de Código e Formatação
```bash
cargo clippy --all-targets -- -D warnings
cargo fmt -- --check
```

### Compilando Binário Release
```bash
cargo build --release
```
O binário será gerado em `target/release/cannelia-install`.

## Geração do Pacote Debian (.deb)
Para gerar o instalador `.deb` autônomo:
```bash
python3 build_deb.py
```
O pacote `cannelia-install_1.0.0_amd64.deb` será gerado na raiz do diretório.

Para instalar no sistema:
```bash
sudo dpkg -i cannelia-install_1.0.0_amd64.deb
sudo apt-get install -f # se houver dependências pendentes
```

> **Nota sobre o frontend (`dist/`):** O diretório `dist/` contém o bundle web pré-compilado (assets JS/CSS, ícones e `catalog.json`) servido pela aplicação; o código-fonte original do frontend não é mantido neste repositório.

