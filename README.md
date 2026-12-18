<p align="center"><img src="assets/logo.png" width="128" alt="Screen Mind"></p>

# Screen Mind

Grabador de pantalla y capturas para **Windows 10/11**, escrito en Rust. Un solo `.exe` de ~400 KB, sin instalador ni dependencias.

## Qué hace

- **Grabar video** (MP4, H.264 por hardware) en **720p, 1080p, 2K y 4K**, a **24, 30 o 60 fps**.
- **Capturas de pantalla** (PNG) de toda la pantalla o de **áreas elegidas con el mouse**.
- **Varias áreas a la vez**: marcá todas las que quieras; cada una se guarda como archivo aparte (`_area1`, `_area2`…), tanto en capturas como en grabaciones.
- Elegís la **carpeta de destino**, la calidad, la pantalla (multi-monitor), una cuenta regresiva y si se graba el cursor.
- **Atajos globales** configurables, pausa/reanudar, ícono en la bandeja y copia al portapapeles.

## Atajos por defecto

| Acción | Atajo |
|---|---|
| Grabar / detener | `Ctrl+F9` |
| Pausar / reanudar | `Ctrl+F10` |
| Captura de pantalla | `Ctrl+F8` |
| Captura de áreas | `Ctrl+F7` |

Todos se pueden cambiar en la ventana.

## Selección de áreas

En el modo **Qué grabar → Áreas con el mouse**, o con **Captura de áreas**, la pantalla se oscurece:

- Arrastrá para marcar un área; repetí para marcar más.
- `Enter`, `Espacio` o doble clic: aceptar.
- Clic derecho: deshacer la última área (o cancelar si no queda ninguna).
- `Esc`: cancelar.

Un área nunca se agranda: si es más chica que la resolución elegida se graba a su tamaño real; si es más grande, se reduce.

## Compilar

Requiere Rust estable y las herramientas de compilación de Visual Studio (MSVC).

```powershell
cargo build --release
```

El ejecutable queda en `target\release\screen-mind.exe`.

## Configuración

Se guarda en `%APPDATA%\ScreenMind\config.ini`. Con la variable de entorno `SCREEN_MIND_CONFIG` se puede usar otro archivo (modo portable). `SCREEN_MIND_LOG=<archivo>` guarda los mensajes de estado, útil para depurar.

## Cómo está hecho

Win32 puro, sin framework de interfaz. Captura con DXGI Desktop Duplication; el escalado y la conversión de color BGRA→NV12 se hacen en la GPU (Video Processor de D3D11) y el codificador H.264 es el de la placa de video vía Media Foundation. Con varias áreas en una misma pantalla se duplica el monitor una sola vez y se alimenta un archivo por área.

## Uso de RAM (medido)

| Estado | Memoria privada (como el Administrador de tareas) |
|---|---|
| En reposo | ~1 MB |
| Grabando 1080p30 | ~5–6 MB |
| Grabando 4K60 | ~6–8 MB |

Cada 4 s la app recorta su *working set*, así que esas cifras son lo que ve el Administrador de tareas. La memoria **comprometida** (virtual) es mayor, ~110–180 MB grabando, porque los controladores de video reservan espacio; no es RAM física en uso.

## Límites conocidos

- Todavía **no graba audio**.
- DXGI no puede capturar contenido protegido (DRM) ni juegos en pantalla completa exclusiva; usá modo ventana sin bordes.
- No soporta HDR.
- Necesita una GPU con codificador H.264 por hardware (cualquier NVIDIA/AMD/Intel de los últimos años).
- La respuesta a los atajos es inmediata, pero iniciar el codificador al grabar tarda ~100 ms. Prometer "menos de 0,5 ms" de extremo a extremo no sería honesto.
- Es software nuevo: puede tener errores. Si encontrás uno, abrí un issue.

## Licencia

MIT
