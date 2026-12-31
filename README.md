# Lumen

Player de música offline para Windows com interface translúcida e desfoque de fundo.

- Download do executável: https://github.com/escautis/Lumen/releases/latest (arquivo único, portátil, não precisa instalar)
- Código-fonte: `main.py` + pacote `lumen/`
- Build local do executável: `dist/Lumen.exe`, gerado por `build.ps1`

## Recursos

- toca arquivos locais: mp3, flac, wav, m4a, aac, ogg, opus, aiff, aif
- biblioteca com busca por título, artista, álbum ou arquivo
- adicionar faixas e pastas (recursivo) ou arrastar e soltar na janela
- capa embutida na faixa ou imagem `cover`/`folder`/`front`/`album` na pasta
- tema escuro e tema claro translúcidos com desfoque real do fundo
- cor de destaque personalizável: rosa, laranja, amarelo, verde, azul, roxo, ciano ou qualquer cor escolhida no seletor; botões e superfícies coloridas usam a cor escolhida e os painéis ganham bordas tingidas com intensidade ajustável (20% por padrão, até 60%)
- fotos de fundo personalizadas com controle de opacidade de 0 a 100%
- várias fotos de fundo com troca automática a cada 45 s e transição suave
- arrastar imagens para a janela também adiciona fotos de fundo
- modo aleatório entre as faixas (botão ou tecla S), sem repetir na mesma rodada
- repetir desligado / todas / uma faixa
- barra de progresso com busca, volume em percentual (0 a 100%) com curva suave, mudo, capa, artista e álbum
- equalizador de 5 bandas com predefinições: Flat, Rock, Pop, Jazz, Clássico, Eletrônica, Grave, Vocal e Personalizado (botão ou tecla E)
- miniatura da capa de cada faixa ao lado do título na biblioteca (com indicador animado na faixa atual)
- ordenação da biblioteca (ordem adicionada, título A–Z/Z–A, artista, álbum e duração)
- coluna da biblioteca mais ampla com escala da lista e largura da coluna personalizáveis (via menu ou arrastando a borda)
- painel de letras permanente ao lado da capa: quando não há `.lrc`, mostra um aviso com instrução em vez de sumir
- letras em arquivo `.lrc` na pasta do áudio: sincronizadas (linha atual destacada, rolagem automática e clique na linha para pular) ou simples ao lado da capa; UTF-8 e Latin-1; o pareamento reconhece nomes diferentes do áudio (remove sufixos como `_private`, `(MP3_160K)`, `(Official Music Video)`, `No.12` e letras unicode estilizadas)
- áudio em thread dedicada: interações na janela e o fechamento para a bandeja não cortam nem engasgam a reprodução
- bandeja do sistema: o X esconde para a bandeja por padrão e a música continua tocando sem falhas; menu com mostrar, tocar/pausar, anterior, próxima e sair; opção "Ao fechar" (Bandeja ou Sair) em Personalizar
- ao restaurar da bandeja ou depois de minimizar e reabrir, a interface é redesenhada por completo e continua respondendo normalmente
- fotos de fundo com opacidade padrão de 88%
- retoma a última faixa, tema, cor de destaque, bordas dos painéis, fotos, opacidade, volume, equalizador e preferências ao reabrir
- janela sem moldura, arrastável, redimensionável, minimizar, maximizar e fechar

## Letras (.lrc)

Coloque o arquivo `.lrc` na mesma pasta do áudio (por exemplo, `musica.mp3` → `musica.lrc`). O nome não precisa ser idêntico: o Lumen ignora acentos, maiúsculas, sufixos de download (`_private`, `_ign`, `(MP3_160K)`), trechos entre parênteses/colchetes como `(Official Music Video)`, `(Lyrics)`, `(Áudio)` e `No.12`, e ainda aproxima nomes com pequenas diferenças.

- com timestamps `[mm:ss.xx]` ou `[mm:ss]`: letra sincronizada, com destaque e rolagem automática; clique em uma linha para pular até ela
- sem timestamps: letra simples exibida ao lado da capa
- aceita as tags `[ti:]`, `[ar:]`, `[al:]` e `[offset:]`, vários timestamps na mesma linha e arquivos em UTF-8 ou Latin-1
- sem arquivo `.lrc`: o painel de letras continua visível com o aviso "Nenhuma letra encontrada" e a dica de colocar o arquivo na pasta do áudio

## Atalhos

- `Espaço`: tocar / pausar
- `←` / `→`: voltar / avançar 5 segundos
- `↑` / `↓`: aumentar / diminuir o volume em 5%
- `S`: ligar / desligar o modo aleatório
- `M`: silenciar / ativar som
- `E`: abrir / fechar o equalizador
- `Ctrl+F`: focar a busca
- `Ctrl+O`: adicionar músicas
- `Ctrl+Shift+O`: adicionar pasta
- `Esc`: fechar o painel de personalização ou o equalizador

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
powershell -NoProfile -ExecutionPolicy Bypass -File .\release.ps1 -Version 1.2.2 -Python "<caminho-do-python>"
```

Aceita `-Notes "texto"` ou `-NotesFile caminho.md` para notas da release.

## Licença

MIT. Veja `LICENSE`.
