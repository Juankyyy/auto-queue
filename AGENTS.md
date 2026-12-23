# Instrucciones para agentes

## Proyecto

LoL Auto Queue es una aplicación de escritorio para Windows 10/11 x64 que detecta el aviso de partida de League of Legends y lo acepta cuando el usuario activa el bot. Está escrita en Rust y usa FastFrame, egui y APIs nativas de Windows.

- `src/ui/` contiene la interfaz, la bandeja y la instancia única; `src/engine/`, el motor; `src/vision/`, la detección; y `src/platform/windows/`, la captura y la entrada nativas.
- `src/ui/i18n.rs` contiene textos localizados; algunos textos también están junto a los componentes. Añade o actualiza ambos idiomas cuando cambies texto visible.
- `src/data.rs` gestiona ajustes, plantillas y migración. Conserva la compatibilidad con versiones anteriores y no leas ni modifiques `stats.json`.
- `assets/` contiene los recursos integrados en el ejecutable. Los cambios visibles para el usuario se documentan en `README.md` y `README.es.md` cuando corresponda.

## Desarrollo y verificación

Ejecuta desde la raíz:

```powershell
cargo fmt --all -- --check
cargo clippy --locked --offline --target x86_64-pc-windows-msvc --all-targets -- -D warnings
cargo test --locked --offline --target x86_64-pc-windows-msvc
```

Si cambias el empaquetado, compila con `cargo build --release --locked --offline --target x86_64-pc-windows-msvc`, ejecuta `./stage-artifact.ps1` y comprueba `target/windows-x64/LoLAutoQueue.exe` y sus atribuciones. Si el cambio requiere una prueba con el cliente real de LoL, indica qué debe comprobar el usuario; no des esa prueba por hecha con los tests automatizados.

## Ramas y commits

- Trabaja en `dev`. Propón el mensaje de commit y espera el OK antes de hacer commits o pushes. «Haz los commits» autoriza el commit y su push a `dev`; no autoriza tocar `main`, crear tags ni publicar.
- Usa Conventional Commits en inglés, con scope cuando aporte contexto (`feat(ui): …`, `fix(bot): …`, `docs: …`). El código, los comentarios y las release notes también van en inglés.
- `main` es la rama estable. Solo integra o sube cambios a `main` cuando el usuario lo autorice, después de validar los cambios. Nunca publiques una release por iniciativa propia.

## Releases

1. Ante una solicitud de release, consulta la última estable publicada en GitHub y revisa los cambios desde su tag hasta el commit que se quiere publicar. El usuario elige la versión; puedes recomendar una, pero no asumas un patch ni cambies la versión que haya elegido. Usa tags `vX.Y.Z`; los tags históricos pueden no llevar `v`.
2. Prepara un título y las notas completas en inglés con el formato de abajo. Toda release lleva tema por defecto, incluidos los patches. Omítelo solo cuando el usuario pida expresamente «sin tema».
3. Presenta la versión, el título y las notas y espera el OK antes de integrar a `main`, crear un tag o ejecutar el workflow.
4. Guarda las notas aprobadas en `release-notes/vX.Y.Z.md` en `main`. Con la aprobación, ejecuta `.github/workflows/auto-release.yml` desde `main` con la versión exacta sin `v`. El workflow valida la última estable, compila, actualiza `version.txt`, crea el tag y publica el borrador tras verificar los archivos.
5. Verifica en GitHub el tag, el título, el cuerpo y los archivos `LoLAutoQueue.exe` y `LoLAutoQueue-licenses.zip`. Si falla después de crear el tag, inspecciona el borrador y el estado remoto antes de recuperarlo manualmente; no vuelvas a despachar la misma versión sin resolverlo.

### Formato con tema

Sigue la distribución de las releases de Steam Auto Status:

1. Título: `vX.Y.Z - The <Theme> Update`. El tema va en inglés y en Title Case. La primera línea del archivo es `<!-- title: vX.Y.Z - The <Theme> Update -->`.
2. Un párrafo breve de introducción que explique qué cambia para el usuario.
3. `## <emoji> <título descriptivo>` para el cambio principal. El encabezado debe relacionarse con el tema sin repetir el título de la release. Incluye un párrafo explicativo y, cuando aporte valor, bullets `- **Nombre**: descripción`.
4. `## ✨ What's new` para el resto de novedades y correcciones relevantes. Deja los requisitos, la instalación y las instrucciones de uso en el README.

### Formato sin tema

Usa `vX.Y.Z` como título y `<!-- title: vX.Y.Z -->` como primera línea. Omite `The … Update` y la sección del cambio protagonista. Conserva una introducción breve si aporta contexto, lista los cambios bajo `## ✨ What's new` y añade `## 🐛 Fixes` si ayuda a separar las correcciones. Las notas siguen siendo curadas y en inglés; el changelog automático no es el cuerpo final.
