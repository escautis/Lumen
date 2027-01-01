# Fedra Music

Player de música offline para Windows, escrito em Rust (v3, visual renovado). Executável único, portátil, sem instalador.

## Recursos

- Reprodução local de MP3, FLAC, WAV, M4A/AAC, OGG Vorbis, AIFF/AIF (decodificação via Symphonia, saída via cpal/WASAPI)
- Fila de áudio com buffer amplo (1,2 s) e thread de áudio em prioridade Pro Audio
- Equalizador de 5 bandas (60 Hz, 230 Hz, 910 Hz, 3,6 kHz, 14 kHz) com 9 presets e modo personalizado, em pop-up flutuante
- Palco central com capa quadrada recortada em círculo e spectrum líquido em ondas preenchidas ao redor do disco: o corpo segue as 48 bandas de frequência e a forma de onda ao vivo dá o relevo; a onda cresce e encolhe com o som real e se recolhe até o disco no silêncio ou ao pausar. O mapeamento é espacial: graves embaixo, médios nas laterais e agudos em cima. A cor vem da capa (aprofundada com contorno escuro no tema claro) e o halo respira enquanto toca
- Spectrum em onda no dock: uma onda líquida preenchida ocupa toda a largura da barra inferior, com a base na borda de baixo e o topo suavizado acompanhando as bandas de frequência (graves à esquerda, agudos à direita) com relevo da forma de onda; fica atrás de todos os controles do dock, usa a cor de destaque do tema (nunca a cor da capa), termina em pontas suavizadas sem cantos quadrados e se recolhe no silêncio, pausa ou com animações reduzidas
- Ícone próprio (bruxa de chapéu com fone e onda de áudio) embutido no executável, na janela, na bandeja e usado como capa padrão
- Letras `.lrc` sincronizadas na mesma pasta da música (clique na linha para pular), com linha ativa destacada e fade inferior; em janelas estreitas (abaixo de 1160 px) a letra vira uma tira no rodapé que abre em painel flutuante ao ser clicada
- Painel de atalhos de teclado (botão `?` na barra superior, tecla `?` ou `F1`), com todos os atalhos em duas colunas
- Reduzir animações em Configurações > Aparência: Automático (segue a preferência do Windows, verificada a cada 2 s), Ligado ou Desligado, persistido no estado
- Biblioteca com capas dos arquivos, miniaturas assíncronas e capa padrão embutida
- Playlists (criar, renomear, excluir, adicionar pela música), Favoritas e Tocadas recentemente
- Ordenação por ordem adicionada, título, artista, álbum, duração e mais/menos tocadas
- Busca por título, artista, álbum ou nome do arquivo
- Foto de fundo com opacidades ajustáveis da foto e dos painéis (liquid glass)
- Temas escuro, claro e automático (acompanha o tema do Windows em tempo real), com miniaturas no seletor, 9 presets de cor de destaque + cor personalizada e textos secundários com contraste AA
- Configurações e Equalizador como pop-ups flutuantes sobre o player (fecham com Esc ou clique fora)
- Escala da lista (85% a 160%) e largura da coluna da biblioteca ajustáveis por arraste, menu rápido ou Configurações
- Modo focado (esconde a barra lateral para destacar capa e letras)
- Bandeja do sistema: fechar ou minimizar manda a janela para a bandeja (fora da barra de tarefas). Clique esquerdo no ícone abre ou fecha o mini player (pop-up compacto acima da bandeja com a capa, "tocando agora", nome, artista, minutagem, play/pausa, anterior e próxima; fecha com Esc, no botão de fechar ou ao perder o foco). Duplo clique restaura a janela na posição e no tamanho normais; o menu do botão direito mantém mostrar, tocar, anterior, próxima e sair
- Arrastar e soltar arquivos ou pastas na janela
- Persistência em `%APPDATA%\FedraMusic\state.json`, com migração automática de `%APPDATA%\Lumen\state.json`

## Atalhos

- `Espaço`: tocar / pausar
- `Ctrl+F`: focar a busca
- `Ctrl+O`: adicionar músicas
- `Ctrl+Shift+O`: adicionar pasta
- `Esc`: fechar menus, atalhos, equalizador rápido, diálogos ou desfocar a busca
- `?` ou `F1`: abrir / fechar o painel de atalhos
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
- `src/ui/`: interface desenhada com egui (`topbar`, `sidebar`, `center`, `settings`, `lyrics`, `dock`, `mini`, `overlays`)
- `src/audio.rs`: motor de áudio (Symphonia + cpal), reamostragem, EQ biquad, limitador e amostragem para o spectrum
- `src/spectrum.rs`: analisador em tempo real (FFT de 2048 pontos, 48 bandas log, envelopes de graves/médios/agudos e forma de onda com ganho fixo e decaimento no silêncio)
- `src/ui/waves.rs`: pintura do halo e do spectrum líquido (bandas + forma de onda) ao redor da capa, com cor da capa ajustada para o tema claro, e da onda de spectrum que preenche o dock atrás dos controles com a cor de destaque do tema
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
