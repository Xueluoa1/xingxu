const fs=require('node:fs'),path=require('node:path');
const {pathToFileURL,fileURLToPath}=require('node:url');
const {randomUUID}=require('node:crypto');
const limit=12*1024*1024;
const types=/^\.(gif|webp|png|apng|svg)$/i;
function managedSticker(src,dir){
  if(!dir||typeof src!=='string'||!src.startsWith('file:///'))return false;
  try{
    const url=new URL(src),file=fileURLToPath(url);
    if(fs.lstatSync(dir).isSymbolicLink())return false;
    if(url.host||url.search||url.hash||!types.test(path.extname(file))||path.relative(dir,file)!==path.basename(file))return false;
    const stat=fs.lstatSync(file);
    return stat.isFile()&&!stat.isSymbolicLink()&&stat.size<=limit&&path.relative(fs.realpathSync(dir),fs.realpathSync(file))===path.basename(file);
  }catch{return false;}
}
// Only local vector geometry, paint servers and SMIL animation of visual attributes.
function safeVectorCss(value){
  const css=value.replace(/url\(\s*#[\w.-]+\s*\)/gi,'').replace(/@(?:-webkit-)?keyframes\s+[\w-]+/gi,'');
  const allowedFunctions=/^(?:rgb|rgba|hsl|hsla|translate[xy]?|rotate|scale[xy]?|matrix|skew[xy]?|cubic-bezier|steps|calc|var)$/i;
  return /^[\w\s{}#.:,%+();*-]*$/.test(css)&&Array.from(css.matchAll(/([\w-]+)\s*\(/g),m=>m[1]).every(name=>allowedFunctions.test(name));

}
function safeSvg(bytes){
  const xml=bytes.toString('utf8').replace(/^\uFEFF?\s*/,'').trim().replace(/^<\?xml\s[^?]*\?>\s*/i,'').replace(/<!--[\s\S]*?-->/g,'');
  if(!/^<svg[\s>]/.test(xml)||/[&\\\u0000-\u0008]/.test(xml))return false;
  const tags=new Set('svg g defs path rect circle ellipse polygon polyline line linearGradient radialGradient stop clipPath mask use title desc style animate animateTransform'.split(' '));
  const attrs=new Set('id class style xmlns xmlns:xlink version viewBox preserveAspectRatio x y x1 y1 x2 y2 cx cy r rx ry width height d points fill fill-opacity fill-rule stroke stroke-width stroke-linecap stroke-linejoin stroke-opacity opacity transform clip-path mask offset stop-color stop-opacity gradientUnits gradientTransform href xlink:href attributeName from to by values dur begin end repeatCount type keyTimes keySplines calcMode additive shape-rendering color'.split(' '));
  const stack=[];let rootDone=false;
  for(const chunk of xml.match(/<[^>]*>|[^<]+|</g)||[]){
    if(!chunk.startsWith('<')){if(stack.at(-1)==='style'){if(!safeVectorCss(chunk))return false;}else if(chunk.trim()&&!['title','desc'].includes(stack.at(-1)))return false;continue;}
    const end=/^<\/([\w:.-]+)\s*>$/.exec(chunk);
    if(end){if(stack.pop()!==end[1])return false;if(!stack.length)rootDone=true;continue;}
    const tag=/^<([\w:.-]+)((?:\s[^<>]*)?)\/?>$/.exec(chunk);
    if(!tag||!tags.has(tag[1])||rootDone||(!stack.length&&tag[1]!=='svg'))return false;
    let rest=chunk.slice(1+tag[1].length).replace(/\/?>$/,'').trim();
    while(rest){
      const attr=/^([\w:.-]+)\s*=\s*(["'])(.*?)\2(?:\s+|$)/s.exec(rest);
      if(!attr||!attrs.has(attr[1]))return false;
      const [,key,,value]=attr;
      if(key==='xmlns'||key==='xmlns:xlink'){
        if(value!==(key==='xmlns'?'http://www.w3.org/2000/svg':'http://www.w3.org/1999/xlink'))return false;
      }else if(key==='style'){if(!safeVectorCss(value))return false;}
      else if(key.endsWith('href')){if(!/^#[\w.-]+$/.test(value))return false;}
      else if(key==='attributeName'){if(!/^(?:[xy][12]?|c[xy]|r[xy]?|opacity|fill|stroke|transform|width|height|d)$/.test(value))return false;}
      else if(!/^[\w\s#.,%+();-]*$/.test(value.replace(/url\(\s*#[\w.-]+\s*\)/gi,''))||/url|\/\*|@/i.test(value.replace(/url\(\s*#[\w.-]+\s*\)/gi,'')))return false;
      rest=rest.slice(attr[0].length);
    }
    if(!chunk.endsWith('/>'))stack.push(tag[1]);else if(!stack.length)rootDone=true;
  }
  return rootDone&&!stack.length;
}
function importSticker(source,dir,pending){
  const ext=path.extname(source).toLowerCase(),st=fs.lstatSync(source);
  if(!types.test(ext)||!st.isFile()||st.size<1||st.size>limit||fs.lstatSync(dir).isSymbolicLink())throw Error('无效图片');
  const data=fs.readFileSync(source);
  const valid=ext==='.svg'?safeSvg(data):ext==='.gif'?/^GIF8[79]a$/.test(data.toString('ascii',0,6)):
    ext==='.webp'?data.toString('ascii',0,4)==='RIFF'&&data.toString('ascii',8,12)==='WEBP':
    data.subarray(0,8).equals(Buffer.from('89504e470d0a1a0a','hex'));
  if(!valid||data.length>limit)throw Error('不支持的图片内容');
  const id='custom_'+randomUUID().replaceAll('-',''),name=id+ext,file=path.join(dir,name);
  fs.writeFileSync(file,data,{flag:'wx'});pending.add(name);
  return {id,name:path.basename(source, path.extname(source)).slice(0,24),src:pathToFileURL(file).href};
}
module.exports={managedSticker,importSticker};
