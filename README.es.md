<p align="center">🌐 <a href="README.md"><strong>Read in English</strong></a></p>

<p align="center"><img src="assets/templates/logo.png" alt="LoL Auto Queue" width="160" /></p>

# LoL Auto Queue

Aplicación de escritorio para Windows que detecta y acepta el aviso de partida de League of Legends cuando activas el bot expresamente.

> **Uso responsable:** úsala solo para ausencias cortas y permanece disponible para jugar cuando empiece la partida. Automatizar clientes de juegos puede entrar en conflicto con los términos de Riot Games. Úsala bajo tu responsabilidad.

## Instalación y requisitos

Descarga `LoLAutoQueue.exe` desde una release del proyecto y ejecútalo en Windows 10 u 11 de 64 bits. No necesita Python, OpenCV ni WebView. Windows 10 y una instalación limpia de Windows aún no se han probado. El bot siempre inicia desactivado.

El cliente de League debe estar visible en un solo monitor. La captura del escritorio no puede ver a través de ventanas superpuestas ni recuperar un cliente minimizado, oculto, recortado o fuera de pantalla. No ejecutes otro bot de autoaceptación simultáneamente.

## Uso

1. Abre la aplicación y activa el bot.
2. Entra en cola en League of Legends y deja el cliente visible.
3. La aplicación detecta el aviso y envía el clic de aceptación. No puede garantizar que el servidor haya aceptado la partida.
4. Si necesitas ajustar la detección, abre Ajustes e inicia la calibración cuando el aviso esté disponible; la captura se realiza tras una cuenta atrás de tres segundos.

Inicio muestra el estado y un registro desplegable. En Ajustes puedes configurar el retardo de 0,1 a 3 segundos, el umbral de detección del 50 al 99 %, el autoapagado o modo continuo, la calibración, el idioma y el cierre a la bandeja. El menú del área de notificación permite mostrar la ventana, cambiar el estado del bot, abrir Ajustes o salir. Una segunda apertura restaura la instancia existente. Llevar el puntero a la esquina del monitor principal detiene el bot.

La plantilla de fábrica en inglés es sintética y no se ha validado con un cliente real en inglés. Consulta los resultados y otras limitaciones en [desarrollo y validación](RUST_DEVELOPMENT.md).

## Datos y migración

Los ajustes y la plantilla calibrada se guardan en `Documents/LoL Auto Queue` dentro de tu perfil de usuario; si no está disponible, se usa el directorio del ejecutable. Los ajustes de Python y las plantillas antiguas se migran sin sobrescribir archivos de destino existentes. Un archivo de ajustes dañado no se sobrescribe silenciosamente. `stats.json` y su historial no se leen, modifican ni eliminan; esta versión no tiene pantalla de estadísticas.

Para volver a Python, cierra la aplicación Rust, restaura un `LoLAutoQueue.exe` de Python descargado anteriormente y ejecútalo. Haz antes una copia de seguridad del perfil y no ejecutes ambas versiones a la vez. El código Python sigue disponible en el historial de Git.

## Desarrollo

Instala Rust estable con MSVC, el SDK de Windows y las herramientas de compilación de Visual C++; después ejecuta desde la raíz del repositorio:

```powershell
cargo fmt --all -- --check
cargo clippy --locked --target x86_64-pc-windows-msvc --all-targets -- -D warnings
cargo test --locked --target x86_64-pc-windows-msvc
cargo build --release --locked --target x86_64-pc-windows-msvc
./stage-artifact.ps1
```

El ejecutable y las atribuciones se preparan en `target/windows-x64/`. El workflow manual de release publica `LoLAutoQueue.exe` y un archivo separado con los avisos de licencia. `version.txt` proporciona la versión del ejecutable. Consulta [desarrollo y validación](RUST_DEVELOPMENT.md) para los fixtures, las pruebas de escritorio y las mediciones históricas.

## Licencia

GPL-3.0; consulta [LICENSE](LICENSE) y [NOTICE.md](NOTICE.md). League of Legends y Riot Games son marcas de sus respectivos propietarios. Este proyecto es independiente.
