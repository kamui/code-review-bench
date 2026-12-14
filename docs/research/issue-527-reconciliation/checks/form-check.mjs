const bytes = new TextEncoder().encode('--sampleBoundary\r\nContent-Disposition: form-data; name="test"\r\n\r\nHello\r\n--sampleBoundary--').buffer
const type = 'Multipart/Form-Data; boundary=sampleBoundary'
const normalized = type.replace(/^[^;]+/, m=>m.toLowerCase())
const form = async (body, media) => {
  try {
    const response = new Response(body, media ? {headers: {'Content-Type':media}} : {})
    return (await response.formData()).get('test') === 'Hello' ? 'pass' : 'wrong value'
  } catch (error) { return error.name }
}
const encoded = new TextEncoder().encode('test=Hello').buffer
console.log(JSON.stringify({
  runtime:process.versions.bun ? 'Bun '+process.versions.bun : 'Node '+process.version,
  raw:await form(bytes,type),
  normalizeMedia:await form(bytes, normalized),
  normalizeAll:await form(bytes,type.toLowerCase()),
  cachedBytesNoHeader:await form(encoded),
  cachedBytesWithHeader:await form(encoded,'application/x-www-form-urlencoded')
}))
