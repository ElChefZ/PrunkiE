# Usado só ao compilar o llama.cpp (ver config.toml).
# O build do llama-cpp-sys-2 desliga o rastreamento de arquivos do MSBuild
# (TrackFileAccess=false) para fugir do limite de 260 caracteres do Windows.
# Sem o rastreamento, as etapas do gerador de shaders do Vulkan (configurar,
# compilar, instalar) rodam fora de ordem e o build falha. Como a pasta de
# compilação já é curta (target-dir no config.toml), o rastreamento pode ficar ligado.
set(CMAKE_VS_GLOBALS "TrackFileAccess=true")

# CRT estatico: o app nao pode depender do Visual C++ Runtime (MSVCP140.dll) no PC do usuario.
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded")
