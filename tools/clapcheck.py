import ctypes, sys
lib = ctypes.CDLL(sys.argv[1])
class Ver(ctypes.Structure): _fields_=[("a",ctypes.c_uint32),("b",ctypes.c_uint32),("c",ctypes.c_uint32)]
INIT=ctypes.CFUNCTYPE(ctypes.c_bool, ctypes.c_char_p)
DEINIT=ctypes.CFUNCTYPE(None)
GETF=ctypes.CFUNCTYPE(ctypes.c_void_p, ctypes.c_char_p)
class Entry(ctypes.Structure): _fields_=[("ver",Ver),("init",INIT),("deinit",DEINIT),("get_factory",GETF)]
e = Entry.in_dll(lib, "clap_entry")
print("clap version", e.ver.a, e.ver.b, e.ver.c, "init", e.init(sys.argv[1].encode()))
f = e.get_factory(b"clap.plugin-factory")
COUNT=ctypes.CFUNCTYPE(ctypes.c_uint32, ctypes.c_void_p)
class Desc(ctypes.Structure): _fields_=[("ver",Ver),("id",ctypes.c_char_p),("name",ctypes.c_char_p),("vendor",ctypes.c_char_p)]
GETD=ctypes.CFUNCTYPE(ctypes.POINTER(Desc), ctypes.c_void_p, ctypes.c_uint32)
class Factory(ctypes.Structure): _fields_=[("count",COUNT),("get_desc",GETD)]
fac = ctypes.cast(f, ctypes.POINTER(Factory)).contents
n = fac.count(f); d = fac.get_desc(f,0).contents
print("plugins", n, d.id.decode(), d.name.decode(), d.vendor.decode())
e.deinit()
