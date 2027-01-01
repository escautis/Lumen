# Fedra Music

Player de música offline para Windows com interface preto e branco em vidro líquido (liquid glass), foto de fundo com opacidades ajustáveis, biblioteca com playlists, favoritas, recentes, letras sincronizadas e equalizador de 5 bandas.

- Download do executável: https://github.com/escautis/Lumen/releases/latest (arquivo único, portátil, não precisa instalar)
- Código-fonte: `main.py` + pacote `fedra/`
- Build local do executável: `dist/FedraMusic.exe`, gerado por `build.ps1`

## Recursos

- toca arquivos locais: mp3, flac, wav, m4a, aac, ogg, opus, aiff, aif
- interface em 3 colunas: **Biblioteca / Navegação**, **Capa em destaque** e **Letras sincronizadas** (recolhível), com painéis, barra superior, abas e barra inferior em vidro líquido translúcido e minimalista
- tema padrão preto e branco (escuro e claro monocromáticos), com cores de destaque opcionais nas configurações
- navegação com histórico (`<` e `>`): **Biblioteca**, **Playlists** (inclui **Favoritas** automática e playlists personalizadas), **Tocadas recentemente** e **Configurações**
- busca instantânea por título, artista, álbum ou arquivo
- adicionar músicas e pastas (recursivo) ou arrastar e soltar na janela
- miniatura da capa individual em cada faixa da lista (com arte padrão do Fedra Music quando não há capa), carregada em segundo plano para não travar a interface, e indicador de reprodução na faixa atual
- coluna de álbum e duração alinhadas na lista de músicas
- ordenação da biblioteca: ordem adicionada, título (A–Z / Z–A), artista (A–Z / Z–A), álbum (A–Z / Z–A), duração (menor → maior / maior → menor) e reproduções (mais tocadas → menos tocadas / menos tocadas → mais tocadas)
- contagem de reproduções persistida por faixa
- foto de fundo personalizada com **Opacidade da foto** e **Opacidade das abas e painéis** ajustáveis por controles deslizantes em **Configurações**, com fundo desfocado atrás dos painéis de vidro
- escala da lista (85% a 160%) e largura da coluna da biblioteca ajustáveis arrastando a borda, via menu rápido ou em **Configurações**
- painel de letras `.lrc` sincronizadas (alinhado à esquerda, linha atual destacada, clique na linha para pular) e letras simples
- equalizador de 5 bandas com predefinições (`Flat`, `Rock`, `Pop`, `Jazz`, `Clássico`, `Eletrônica`, `Grave`, `Vocal` e `Personalizado`) em **Configurações** e no botão rápido da barra inferior (`E`)
- reprodução suave: buffer de áudio ampliado, prioridade elevada para a thread de áudio e carregamento assíncrono de capas para evitar engasgos durante rolagem, buscas, ordenação e troca de tema
- modo aleatório (`S`), repetir (`desligado` / `todas` / `uma`), barra de progresso e volume com curva suave
- modo focado (esconde a barra lateral para destacar capa e letras)
- bandeja do sistema com controles rápidos e opção **Ao fechar** (`Bandeja` ou `Sair`)
- migração automática dos dados anteriores do Lumen (`%APPDATA%\Lumen\state.json` → `%APPDATA%\FedraMusic\state.json` e fotos de fundo em `%APPDATA%\FedraMusic\backgrounds\`), incluindo a foto de fundo quando houver

## Atalhos

- `Espaço`: tocar / pausar
- `←` / `→`: voltar / avançar 5 segundos
- `↑` / `↓`: aumentar / diminuir o volume em 5%
- `S`: ligar / desligar o modo aleatório
- `M`: silenciar / ativar som
- `E`: abrir / fechar o equalizador rápido
- `L`: mostrar / ocultar o painel de letras
- `Ctrl+F`: focar a busca
- `Ctrl+O`: adicionar músicas
- `Ctrl+Shift+O`: adicionar pasta
- `Esc`: fechar equalizador rápido / desfocar busca

## Onde os dados ficam

`%APPDATA%\FedraMusic\state.json` e fotos de fundo em `%APPDATA%\FedraMusic\backgrounds\`

## Recompilar

```powershell
python -m pip install -r requirements-build.txt
powershell -ExecutionPolicy Bypass -File .\build.ps1 -Python "<caminho-do-python>"
```

## Publicar uma atualização

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\release.ps1 -Version 2.1.0 -Python "<caminho-do-python>"
```

## Licença

MIT. Veja `LICENSE`.
