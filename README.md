# Lumen

Player de música offline para Windows com interface em vidro líquido inspirada no iOS.

- Download do executável: https://github.com/escautis/Lumen/releases/latest (arquivo único, portátil, não precisa instalar)
- Código-fonte: `main.py` + pacote `lumen/`
- Build local do executável: `dist/Lumen.exe`, gerado por `build.ps1`

## Recursos

- toca arquivos locais: mp3, flac, wav, m4a, aac, ogg, opus, aiff, aif
- biblioteca com busca por título, artista, álbum ou arquivo
- adicionar faixas e pastas (recursivo) ou arrastar e soltar na janela
- capa embutida na faixa ou imagem `cover`/`folder`/`front`/`album` na pasta
- tema escuro e tema claro em vidro fosco, com desfoque real do fundo
- fotos de fundo personalizadas com controle de opacidade de 0 a 100%
- várias fotos de fundo com troca automática a cada 45 s e transição suave
- arrastar imagens para a janela também adiciona fotos de fundo
- modo aleatório entre as faixas (botão ou tecla S), sem repetir na mesma rodada
- repetir desligado / todas / uma faixa
- barra de progresso com busca, volume, mudo, capa, artista e álbum
- retoma a última faixa, tema, fotos, opacidade, volume e modo aleatório ao reabrir
- janela sem moldura, arrastável, redimensionável, minimizar, maximizar e fechar

## Atalhos

- `Espaço`: tocar / pausar
- `←` / `→`: voltar / avançar 5 segundos
- `S`: ligar / desligar o modo aleatório
- `M`: silenciar / ativar som
- `Ctrl+F`: focar a busca
- `Ctrl+O`: adicionar músicas
- `Ctrl+Shift+O`: adicionar pasta
- `Esc`: fechar painel de personalização ou sair da busca

## Onde os dados ficam

`%APPDATA%\Lumen\state.json` e `%APPDATA%\Lumen\backgrounds\`

As fotos escolhidas são copiadas para essa pasta, então continuam funcionando mesmo se o arquivo original for movido.

## Recompilar

```powershell
python -m pip install -r requirements-build.txt
powershell -ExecutionPolicy Bypass -File .\build.ps1 -Python "<caminho-do-python>"
```

O ícone é gerado por `tools/make_icon.py`.

## Publicar uma atualização

O script `release.ps1` automatiza o ciclo completo: atualiza a versão em `lumen/__init__.py`, rebuilda o exe, roda o selftest de áudio, commita, envia para o GitHub, cria a tag e publica a release com o `Lumen.exe` anexado.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\release.ps1 -Version 1.0.1 -Python "<caminho-do-python>"
```

Aceita `-Notes "texto"` ou `-NotesFile caminho.md` para notas da release.

## Licença

MIT. Veja `LICENSE`.
