const fs = require('fs');
const path = require('path');
const { app, nativeImage, shell } = require('electron');
const koffi = require('koffi');
const user = koffi.load('user32.dll'), gdi = koffi.load('gdi32.dll');
const shell32 = koffi.load('shell32.dll'), controls = koffi.load('comctl32.dll');
const {storePng,iconItems,migrateEntries,cached}=require('./icon-cache');
const ICON_VERSION = 3;
const ICON_SIZE = 128;
const extract = user.func('uint32 __stdcall PrivateExtractIconsW(str16, int, int, int, _Out_ void **, void *, uint32, uint32)');
const fileInfo = koffi.struct({
  hIcon:'void *', iIcon:'int', attributes:'uint32', displayName:'uint16_t[260]', typeName:'uint16_t[80]'
});
const getInfo = shell32.func('uintptr __stdcall SHGetFileInfoW(str16, uint32, void *, uint32, uint32)');
const getList = shell32.func('int32 __stdcall SHGetImageList(int, void *, _Out_ void **)');
const getListIcon = controls.func('void * __stdcall ImageList_GetIcon(void *, int, uint32)');
const getListSize = controls.func('int __stdcall ImageList_GetIconSize(void *, _Out_ int *, _Out_ int *)');
const release = koffi.load('shlwapi.dll').func('void __stdcall IUnknown_AtomicRelease(_Inout_ void **)');
const iidImageList = Buffer.from('2659eb462e5817409fdfe8998daa0950','hex');
const destroyIcon = user.func('int __stdcall DestroyIcon(void *)');
const draw = user.func('int __stdcall DrawIconEx(void *, int, int, void *, int, int, uint32, void *, uint32)');
const createDC = gdi.func('void * __stdcall CreateCompatibleDC(void *)');
const deleteDC = gdi.func('int __stdcall DeleteDC(void *)');
const createBitmap = gdi.func('void * __stdcall CreateDIBSection(void *, void *, uint32, _Out_ void **, void *, uint32)');
const select = gdi.func('void * __stdcall SelectObject(void *, void *)');
const deleteObject = gdi.func('int __stdcall DeleteObject(void *)');
const fill = gdi.func('int __stdcall PatBlt(void *, int, int, int, int, uint32)');
const flush = gdi.func('int __stdcall GdiFlush()');

// 接管 HICON。在原始尺寸下合成黑白两张底图，恢复预乘 BGRA 和旧图标的单色遮罩。
function rasterize(handle, size) {
  if (!handle) return null;
  let dc, bitmap, previous;
  try {
    const header = Buffer.alloc(40), bits = [null];
    header.writeUInt32LE(40);
    header.writeInt32LE(size, 4);
    header.writeInt32LE(-size, 8);
    header.writeUInt16LE(1, 12);
    header.writeUInt16LE(32, 14);
    dc = createDC(null);
    if (!dc) return null;
    bitmap = createBitmap(dc, header, 0, bits, null, 0);
    if (!bitmap || !bits[0]) return null;
    previous = select(dc, bitmap);
    if (!previous) return null;
    function render(background) {
      if (!fill(dc, 0, 0, size, size, background) ||
          !draw(dc, 0, 0, handle, size, size, 0, null, 3)) throw Error('Icon drawing failed');
      flush();
      return Buffer.from(koffi.decode(bits[0], 'uint8_t', size * size * 4));
    }
    const dark = render(0x00000042), light = render(0x00ff0062);
    let right = 0, bottom = 0;
    for (let i = 0; i < dark.length; i += 4) {
      const alpha = 255 - Math.max(0, light[i] - dark[i]);
      dark[i + 3] = alpha;
      if (alpha) {
        const pixel = i / 4;
        right = Math.max(right, pixel % size + 1);
        bottom = Math.floor(pixel / size) + 1;
      }
    }
    if (!right) return null;
    return {image:nativeImage.createFromBitmap(dark, {width:size, height:size}), extent:Math.max(right,bottom)};
  } finally {
    if (previous) select(dc, previous);
    if (bitmap) deleteObject(bitmap);
    if (dc) deleteDC(dc);
    destroyIcon(handle);
  }
}

function resourceIcon(file, index) {
  const handle = [null];
  if (extract(file, index, ICON_SIZE, ICON_SIZE, handle, null, 1, 0) !== 1) return null;
  return rasterize(handle[0], ICON_SIZE)?.image;
}

function listIcon(index, listType) {
  const list = [null], width = [0], height = [0];
  if (getList(listType, iidImageList, list) < 0 || !list[0]) return null;
  try {
    if (!getListSize(list[0], width, height) || width[0] !== height[0] || width[0] <= 0) return null;
    return rasterize(getListIcon(list[0], index, 1 /* ILD_TRANSPARENT */), width[0]);
  } finally {
    release(list);
  }
}

function systemIcon(file) {
  const info = Buffer.alloc(koffi.sizeof(fileInfo));
  if (!getInfo(file, 0, info, info.length, 0x4000 /* SHGFI_SYSICONINDEX */)) return null;
  const index = info.readInt32LE(koffi.offsetof(fileInfo, 'iIcon'));
  const jumbo = listIcon(index, 4 /* SHIL_JUMBO */);
  const extra = listIcon(index, 2 /* SHIL_EXTRALARGE */);
  if (jumbo && jumbo.extent > 128) {
    // 保留 Shell 专为小尺寸设计的文档笔画。
    return iconData(jumbo.image.resize({width:ICON_SIZE, quality:'best'}), extra?.image);
  }
  // 某些老图标只占 Jumbo 左上角。优先使用 Shell 实际提供的 ExtraLarge 帧。
  if (extra) return iconData(extra.image);
  if (!jumbo) return null;
  const edge = [16,24,32,48,64,96,128].find(n => n >= jumbo.extent);
  return iconData(jumbo.image.crop({x:0,y:0,width:edge,height:edge}));
}

function iconData(image, small = image) {
  const icon = storePng(image.toPNG());
  const icon48 = small === image && image.getSize().width <= 48 ? icon :
    storePng((small.getSize().width > 48 ? small.resize({width:48, quality:'best'}) : small).toPNG());
  return {icon, icon48, iconVersion:ICON_VERSION};
}

async function iconEntry(file, keepCached = false) {
  if (typeof file !== 'string' || !file) return {icon:''};
  let target = file;
  try {
    if (/\.lnk$/i.test(file)) {
      const link = shell.readShortcutLink(file);
      if (link.target && fs.existsSync(link.target)) target = link.target;
      if (link.icon) {
        const src = link.icon.replace(/%([^%]+)%/g, (part,key) => process.env[key] || part);
        const custom = resourceIcon(src, link.iconIndex || 0);
        if (custom) return iconData(custom);
      }
      if (keepCached && link.target && target === file) return {icon:''};
    }
    if (/\.(exe|dll|ico)$/i.test(target)) {
      const image = resourceIcon(target, 0);
      if (image) return iconData(image);
    }
  } catch (_) {}
  try {
    const entry = systemIcon(file);
    if (entry) return entry;
  } catch (_) {}
  try {
    const image = await app.getFileIcon(target, {size:'large'});
    if (image.isEmpty()) return {icon:''};
    const icon = storePng(image.toPNG());
    return {icon, icon48:icon};
  } catch (_) { return {icon:''}; }
}
async function fileIcon(file) { return (await iconEntry(file)).icon; }

async function refreshOrganizerIcons(state) {
  let changed = migrateEntries(state);
  const byPath = new Map();
  for (const item of iconItems(state)) {
    if (!item || typeof item.p !== 'string' || !item.p || (cached(item.icon) && (!item.icon48||cached(item.icon48)) && item.iconVersion >= ICON_VERSION)) continue;
    const key = path.win32.normalize(item.p).toLowerCase();
    if (!byPath.has(key)) byPath.set(key, fs.existsSync(item.p) ? await iconEntry(item.p, true) : null);
    const entry = byPath.get(key);
    if (entry?.icon && (entry.iconVersion || !cached(item.icon))) {
      delete item.icon48;
      Object.assign(item, entry);
      changed = true;
    }
  }
  return changed;
}

module.exports = { fileIcon, iconEntry, refreshOrganizerIcons };
