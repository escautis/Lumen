# Fedra Music - instrucoes para agentes

## Regra permanente: publicar toda atualizacao automaticamente

O dono do repositorio pediu que cada atualizacao do app seja publicada sem pedir confirmacao:
buildar o exe, commitar, enviar para o GitHub e criar a release com o exe anexado.

Nao perguntar "posso subir?" nem esperar autorizacao. So interromper se a autenticacao do GitHub
estiver expirada ou se algo falhar de forma que exija uma decisao do dono.

## Fluxo de atualizacao

1. Fazer as mudancas no codigo em `src/` (e `assets/` quando mudar arte).
2. Atualizar a versao em `Cargo.toml`.
3. Rodar os testes cabiveis (compilar release, harness `--features harness`, smoke test de UI e audio).
4. Publicar:

   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File .\release.ps1 -Version X.Y.Z -NotesFile .\notas.md
   ```

   O `release.ps1` confere a versao do `Cargo.toml`, rebuilda `dist\FedraMusic.exe` via `build.ps1`,
   commita (`release vX.Y.Z`), envia branch e tag `vX.Y.Z` e cria a release em `escautis/Fedra` com `FedraMusic.exe` anexado.

   Notas da release (obrigatorio de agora em diante): escrever um arquivo de notas em portugues, em markdown,
   com as novidades e correcoes da versao (reescrita, mudancas de interface, correcoes, compatibilidade,
   o que ficou de fora), e passa-lo em `-NotesFile`. O script anexa o SHA-256 do exe se faltar.
   A release `v3.0.0` teve as notas editadas manualmente uma unica vez; de agora em diante cada versao
   e uma release nova com suas proprias notas.

5. Responder com links do repo, da release e do download direto, mais o que mudou.

## Regras de versionamento e repositorio

- Semver `X.Y.Z`: correcao/ajuste visual sobe Z, recurso novo sobe Y, mudanca grande sobe X.
- O repositorio e publico: `escautis/Fedra`, branch `main`. O historico anterior (versao Python, ate `v2.1.0`) foi preservado no mesmo repositorio (antes chamado `escautis/Lumen`).
- Tags e releases ja publicadas sao imutaveis: nunca mover tag, nunca reaproveitar versao, nunca editar notas de release antiga. Qualquer mudanca entra numa versao nova.
- Nunca commitar `target/`, `dist/` ou `*.pdb`; o exe vai somente como asset da release.
- O executavel de teste final fica em `dist\FedraMusic.exe` (ignorado pelo git).
- `README.md` deve refletir recursos novos e atalhos.

## Stack

- Rust estavel `stable-x86_64-pc-windows-gnu` (sem MSVC nem admin), egui/eframe 0.31, cpal 0.16, symphonia 0.5, lofty 0.21, image 0.25, rfd, tray-icon, muda.
- UI custom-painted em `src/ui/` (topbar, sidebar, center, lyrics, dock, settings, overlays) com `src/widgets.rs`, `src/theme.rs`, `src/icons.rs`, `src/backdrop.rs`.
- Driver de testes in-process em `src/bin/fedra_harness.rs` (feature `harness`).
- Caminhos com espaco quebram o linker GNU: usar `CARGO_TARGET_DIR` fora da pasta do projeto (o `build.ps1` ja faz isso).

## Ambiente desta maquina

- Toolchain: `%TEMP%\opencode\rust_tc`; MinGW em `%TEMP%\opencode\msys_bu\mingw64\bin`
- Python 3.12: `C:\Users\Vitor\AppData\Local\Programs\Python\Python312\python.exe`
- git: `C:\Program Files\Git\cmd\git.exe`
- gh: `C:\Program Files\GitHub CLI\gh.exe`
