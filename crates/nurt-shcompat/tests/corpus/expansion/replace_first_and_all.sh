v=hello-world-hello
echo "${v/hello/X}" "${v//hello/X}" "${v/o/0}" "${v//o/0}" "${v/#hello/X}" "${v/%hello/X}" "${v/%world/X}"
