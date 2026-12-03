// Types into the macOS VM over tart's VNC server (`tart run --vnc-experimental`,
// Virtualization.framework's own), whose keys arrive as the VM's keyboard, so
// they reach the lock screen and the login window, which take no synthetic
// input from inside the VM. scripts/tart-vm.sh builds it on the Mac host and
// uses it to type the test user's password for session-check.
//
//   vnc-keys PORT    stdin: the VNC password on the first line; then each
//                    line that comes is typed, with Return, as it comes, on
//                    the one connection, until stdin ends
//
// So a connection can be made while the screen is unlocked and typed into
// once it locks: twice in five tries, the VM stopped at a new connection to
// its locked screen. Both passwords come on stdin, never on the command line.
// Only printable ASCII is typed; a tab types Tab.
import CommonCrypto
import Foundation

func fail(_ message: String) -> Never {
  FileHandle.standardError.write("vnc-keys: \(message)\n".data(using: .utf8)!)
  exit(1)
}

guard CommandLine.arguments.count == 2, let port = UInt16(CommandLine.arguments[1]) else {
  fail("usage: vnc-keys PORT, with the VNC password and the text on stdin")
}
guard let vncPassword = readLine() else { fail("no VNC password on stdin") }

let fd = socket(AF_INET, SOCK_STREAM, 0)
var address = sockaddr_in()
address.sin_family = sa_family_t(AF_INET)
address.sin_port = port.bigEndian
address.sin_addr.s_addr = inet_addr("127.0.0.1")
let connected = withUnsafePointer(to: &address) {
  $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
    connect(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
  }
}
guard connected == 0 else { fail("can't connect to 127.0.0.1:\(port)") }

func read(_ count: Int) -> [UInt8] {
  var buffer = [UInt8](repeating: 0, count: count)
  var got = 0
  while got < count {
    let n = buffer.withUnsafeMutableBytes { Darwin.read(fd, $0.baseAddress! + got, count - got) }
    guard n > 0 else { fail("the VNC server closed the connection") }
    got += n
  }
  return buffer
}
func write(_ bytes: [UInt8]) {
  let n = bytes.withUnsafeBytes { Darwin.write(fd, $0.baseAddress!, bytes.count) }
  guard n == bytes.count else { fail("can't write to the VNC server") }
}
func u32(_ bytes: [UInt8]) -> UInt32 { bytes.reduce(0) { $0 << 8 | UInt32($1) } }
func bigEndian<T: FixedWidthInteger>(_ value: T) -> [UInt8] {
  withUnsafeBytes(of: value.bigEndian, Array.init)
}

// RFB 3.8 (RFC 6143) with VNC authentication: the challenge encrypted with
// DES, keyed by the password's first 8 bytes, each bit-reversed.
guard String(decoding: read(12), as: UTF8.self).hasPrefix("RFB 003.") else { fail("not a VNC server") }
write(Array("RFB 003.008\n".utf8))
let types = read(Int(read(1)[0]))
guard types.contains(2) else { fail("the VNC server doesn't offer VNC authentication (\(types))") }
write([2])
var desKey = [UInt8](repeating: 0, count: 8)
for (i, byte) in vncPassword.utf8.prefix(8).enumerated() {
  for bit in 0..<8 where byte & (1 << bit) != 0 { desKey[i] |= 0x80 >> bit }
}
let challenge = read(16)
var response = [UInt8](repeating: 0, count: 16)
var moved = 0
guard CCCrypt(CCOperation(kCCEncrypt), CCAlgorithm(kCCAlgorithmDES), CCOptions(kCCOptionECBMode),
              desKey, 8, nil, challenge, 16, &response, 16, &moved) == kCCSuccess else { fail("DES failed") }
write(response)
guard u32(read(4)) == 0 else { fail("the VNC server refused the password") }
write([1]) // ClientInit: share the desktop
_ = read(20) // ServerInit: the screen's size and pixel format
_ = read(Int(u32(read(4)))) // and its name
// Virtualization.framework's server stops the whole VM at a FIXME assertion
// for a client that doesn't list these pseudo-encodings (DesktopSize,
// ExtendedDesktopSize, Cursor, CursorPos, LastRect) beside Raw.
let encodings: [Int32] = [0, -223, -308, -239, -232, -224]
write([2, 0] + bigEndian(UInt16(encodings.count)) + encodings.flatMap { bigEndian($0) })

func key(_ sym: UInt32, down: Bool) {
  write([4, down ? 1 : 0, 0, 0] + bigEndian(sym))
  usleep(30_000)
}
func press(_ sym: UInt32, shift: Bool = false) {
  if shift { key(0xffe1, down: true) }
  key(sym, down: true)
  key(sym, down: false)
  if shift { key(0xffe1, down: false) }
}

let shifted = Set("ABCDEFGHIJKLMNOPQRSTUVWXYZ~!@#$%^&*()_+{}|:\"<>?".unicodeScalars)
while let line = readLine() {
  // Shift alone first, to wake the screen without typing anything.
  press(0xffe1)
  sleep(1)
  for scalar in line.unicodeScalars {
    switch scalar {
    case "\t": press(0xff09) // Tab
    case " "..."~": press(scalar.value, shift: shifted.contains(scalar)) // ASCII keysyms are the characters
    default: fail("can't type a character outside printable ASCII")
    }
  }
  press(0xff0d) // Return
}
close(fd)
