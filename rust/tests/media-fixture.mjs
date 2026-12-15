import {execFile} from 'node:child_process';
import {copyFile,writeFile} from 'node:fs/promises';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {promisify} from 'node:util';

const root=fileURLToPath(new URL('../',import.meta.url));

export async function prepareMediaFixture(folder){
  const fixture=path.join(folder,'MediaFixture.exe');
  const windir=process.env.SystemRoot;
  const framework=path.join(windir,'Microsoft.NET','Framework64','v4.0.30319');
  const winmd=path.join(windir,'System32','WinMetadata');
  const refs=['Windows.Foundation','Windows.Media','Windows.Storage'].map(n=>path.join(winmd,n+'.winmd'));
  refs.push(...['System.Runtime.WindowsRuntime.dll','System.Runtime.dll','System.Runtime.InteropServices.WindowsRuntime.dll'].map(n=>path.join(framework,n)));
  await promisify(execFile)(path.join(framework,'csc.exe'),['/nologo','/target:winexe','/platform:x64','/out:'+fixture,...refs.map(f=>'/r:'+f),path.join(root,'tests','MediaFixture.cs')],{windowsHide:true});
  const pcm=Buffer.alloc(44+8000*2*60);
  pcm.write('RIFF');pcm.writeUInt32LE(pcm.length-8,4);pcm.write('WAVEfmt ',8);pcm.writeUInt32LE(16,16);
  pcm.writeUInt16LE(1,20);pcm.writeUInt16LE(1,22);pcm.writeUInt32LE(8000,24);pcm.writeUInt32LE(16000,28);pcm.writeUInt16LE(2,32);pcm.writeUInt16LE(16,34);
  pcm.write('data',36);pcm.writeUInt32LE(pcm.length-44,40);
  await writeFile(path.join(folder,'silence.wav'),pcm);
  await copyFile(path.join(root,'assets','logo.png'),path.join(folder,'cover.png'));
  return fixture;
}
