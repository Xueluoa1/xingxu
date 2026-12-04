// 控制中心应用样式、主进程迁移旧配置时共用这组 TranslucentTB 参数。
const TB_PRESET = {
  classic: {fill:'solid', c1:'#e9e9f2'},
  glass:   {fill:'translucent', c1:'#2b2840', op:55},
  glass2:  {fill:'translucent', c1:'#f6f8fa', op:68},
  amber:   {fill:'translucent', c1:'#261d18', op:62},
  dark:    {fill:'solid', c1:'#111116'},
  gold:    {fill:'translucent', c1:'#171411', op:72},
  aurora:  {fill:'translucent', c1:'#0f1726', op:70},
  jade:    {fill:'translucent', c1:'#192623', op:68},
  sand:    {fill:'translucent', c1:'#f3ece0', op:78},
  minimal: {fill:'solid', c1:'#ffffff'},
  liquid:  {fill:'translucent', c1:'#213849', op:52}
};
if (typeof module !== 'undefined') module.exports = TB_PRESET;
