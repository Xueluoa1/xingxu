cbuffer Geometry : register(b0) {
    float4 rects[8];
    float4 attrs[8];
    float4 panel;
    float4 weather;
    float4 params;
    float4 tint;
};
Texture2D<float4> ink : register(t0);
float4 vs(uint id:SV_VertexID):SV_POSITION {
    return float4(id==1?3:-1, id==2?-3:1,0,1);
}
float shape(float2 pos) {
    float d=1e6;
    [loop] for(int i=0;i<(int)params.x;i++){
        float4 b=rects[i];
        float2 p=pos-b.xy;
        float r=attrs[i].x, a=attrs[i].y;
        float2 z=abs(p)-b.zw+r;
        float q=length(max(z,0))+min(max(z.x,z.y),0)-r;
        if(a>0 && p.y<0){
            float t=p.y+b.w, x=abs(p.x)-b.z;
            q=(t<a)? max(max(-t,a-length(float2(max(a-x,0),a-t))),x-a):max(x,-t);
        }
        float k=params.y;
        float h=max(k-abs(q-d),0);
        d=min(q,d)-0.25*h*h/max(0.0001,k);
    }
    return d;
}
float4 ps(float4 p:SV_POSITION):SV_TARGET{
    float d=shape(p.xy);
    float mask=saturate(0.5-d);
    float edge=mask-saturate(-0.5-d);
    float s=params.z;
    // Shadow is multiplied by (1-mask). Fully covered pixels need neither
    // shifted distance evaluation. Outside the rim no ink or sky is visible.
    float shadow=0;
    [branch] if(mask<1){
        float a=max(0,shape(p.xy-float2(0,2*s)))/s;
        float b=max(0,shape(p.xy-float2(0,7*s)))/s;
        shadow=0.19*exp2(-a*a/18)+0.165*exp2(-b*b/126);
        if(mask==0) return float4(0,0,0,shadow);
    }
    float2 delta=(p.xy-rects[0].xy)/s;
    float halo=exp2(-dot(delta/float2(145,62),delta/float2(145,62)));
    float reveal=saturate(params.w);
    float3 body=tint.rgb+float3(.024,.025,.043)*halo*reveal;
    float2 local=float2(delta.x,p.y/s-panel.w);
    if(panel.x>0){
        float day=panel.x==1?1:0;
        float3 sky=lerp(float3(.052,.074,.165),float3(.055,.235,.48),day);
        float clouds=saturate(panel.y*.17);
        sky=lerp(sky,sky.bgr*.48+.065,clouds*.54);
        sky+=float3(.12,.15,.18)*saturate(local.y/200);
        // A short sky reveal shares the expansion spring. No free-running clock.
        float2 sun=(local-float2(151,33+18*(1-weather.y)))/42;
        sky+=float3(.24,.16,.07)*exp2(-dot(sun,sun));
        if(day<.5){
            float2 cell=floor(local/19);
            float2 centre=frac(cell*float2(.754,.569)+cell.yx*float2(.318,.718));
            float spark=length((frac(local/19)-.18-centre*.64)*19);
            sky+=.36*saturate(1-spark)*step(.62,centre.x);
        }
        if(weather.x>=0){
            float2 q=local-float2(-152,107);
            float t=saturate(q.x/53);
            float3 ramp=lerp(float3(.24,.77,1),float3(1,.65,.22),t);
            sky=lerp(sky,ramp,saturate(1.75-length(q-float2(t*53,0))));
            sky=lerp(sky,float3(1,1,1),saturate(3-length(q-float2(weather.x*53,0))));
        }
        body=lerp(body,sky,reveal);
    }
    float4 glyph=ink.Load(int3(int2(p.xy),0));
    // The side capsule widens along X. Fade the entire upright panel as
    // space opens, including its header near the anchored edge.
    if(attrs[0].z>0 && panel.z>=0) glyph*=smoothstep(.22,.9,reveal);
    else if(local.y>40 && panel.z>=0) glyph*=smoothstep(.22,.9,reveal);
    float4 base=float4(body*tint.a,tint.a);
    base=base*(1-glyph.a)+glyph;
    float4 outp=base*mask;
    float rim=edge*(.13+.085*halo);
    outp+=rim*(float4(.73,.85,1,1)-base);
    outp.a+=shadow*(1-mask);
    return outp;
}
