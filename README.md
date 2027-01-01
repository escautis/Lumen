# Fedra Music

Player de música offline para Windows, escrito em Rust (v3, visual renovado). Executável único, portátil, sem instalador.

## Recursos

- Reprodução local de MP3, FLAC, WAV, M4A/AAC, OGG Vorbis, AIFF/AIF (decodificação via Symphonia, saída via cpal/WASAPI)
- Fila de áudio com buffer amplo (1,2 s) e thread de áudio em prioridade Pro Audio
- Equalizador de 5 bandas (60 Hz, 230 Hz, 910 Hz, 3,6 kHz, 14 kHz) com 9 presets e modo personalizado, em pop-up flutuante
- Palco central com capa circular, spectrum reativo em ondas ao redor do disco (analisador FFT + forma de onda do áudio ao vivo: graves, médios e agudos movem os anéis; cores extraídas da capa da música, com a cor de destaque como reserva) e halo que respira enquanto toca
- Ícone próprio (bruxa de chapéu com fone e onda de áudio) embutido no executável, na janela, na bandeja e usado como capa padrão
- Letras `.lrc` sincronizadas na mesma pasta da música (clique na linha para pular), com linha ativa destacada e fade inferior
- Biblioteca com capas dos arquivos, miniaturas assíncronas e capa padrão embutida
- Playlists (criar, renomear, excluir, adicionar pela música), Favoritas e Tocadas recentemente
- Ordenação por ordem adicionada, título, artista, álbum, duração e mais/menos tocadas
- Busca por título, artista, álbum ou nome do arquivo
- Foto de fundo com opacidades ajustáveis da foto e dos painéis (liquid glass)
- Temas escuro, claro e automático (acompanha o tema do Windows em tempo real), com miniaturas no seletor e 9 presets de cor de destaque + cor personalizada
- Configurações e Equalizador como pop-ups flutuantes sobre o player (fecham com Esc ou clique fora)
- Escala da lista (85% a 160%) e largura da coluna da biblioteca ajustáveis por arraste, menu rápido ou Configurações
- Modo focado (esconde a barra lateral para destacar capa e letras)
- Bandeja do sistema (mostrar, tocar/pausar, anterior, próxima, sair) e fechar para a bandeja
- Arrastar e soltar arquivos ou pastas na janela
- Persistência em `%APPDATA%\FedraMusic\state.json`, com migração automática de `%APPDATA%\Lumen\state.json`

## Atalhos

- `Espaço`: tocar / pausar
- `Ctrl+F`: focar a busca
- `Ctrl+O`: adicionar músicas
- `Ctrl+Shift+O`: adicionar pasta
- `Esc`: fechar menus, equalizador rápido, diálogos ou desfocar a busca
- `S`: modo aleatório
- `M`: silenciar / ativar som
- `E`: equalizador rápido
- `L`: mostrar / ocultar letras
- `←` / `→`: retroceder / avançar 5 s
- `↑` / `↓`: volume +5% / -5%

## Compilar

Requer toolchain Rust `stable-x86_64-pc-windows-gnu` (não precisa de MSVC nem de privilégios de administrador; o linker `rust-lld` e as bibliotecas do MinGW vêm da própria toolchain).

```powershell
cargo build --release
```

O executável fica em `target\release\FedraMusic.exe`. O `build.rs` embute o ícone e as informações de versão no exe usando o `windres` do MinGW (o mesmo do toolchain GNU).

## Estrutura

- `src/main.rs` / `src/lib.rs`: ponto de entrada e módulos
- `src/app.rs`: estado do app, biblioteca, fila, reprodução, bandeja, atalhos e ciclo de vida
- `src/bin/fedra_harness.rs`: driver de testes in-process (feature opcional `harness`)
- `src/ui/`: interface desenhada com egui (`topbar`, `sidebar`, `center`, `settings`, `lyrics`, `dock`, `overlays`)
- `src/audio.rs`: motor de áudio (Symphonia + cpal), reamostragem, EQ biquad, limitador e amostragem para o spectrum
- `src/spectrum.rs`: analisador em tempo real (FFT de 2048 pontos, 48 bandas log, envelopes de graves/médios/agudos e forma de onda)
- `src/ui/waves.rs`: pintura do halo e das ondas reativas ao redor da capa
- `src/library.rs`: leitura de tags/capas, extração de paleta da capa, cache de miniaturas, letras `.lrc`, store e migração
- `build.rs`: recurso de ícone e versão do executável (windres)
- `src/backdrop.rs`: foto de fundo, vidro fosco e gradientes
- `src/theme.rs`: paletas e derivação do tema
- `src/widgets.rs`, `src/icons.rs`: componentes desenhados à mão e ícones vetoriais
- `assets/`: ícone, capa padrão e licença

## Dados

- Estado: `%APPDATA%\FedraMusic\state.json`
- Fotos de fundo importadas: `%APPDATA%\FedraMusic\backgrounds\`
- Compatível com o estado criado pela versão anterior em Python; na primeira execução, se não houver estado do Fedra Music, importa o de `%APPDATA%\Lumen\state.json`
