using System;
using System.IO;
using System.Threading;
using Windows.Foundation;
using Windows.Media;
using Windows.Media.Core;
using Windows.Media.Playback;
using Windows.Storage;
using Windows.Storage.Streams;

class MediaFixture {
    static readonly string Folder = AppDomain.CurrentDomain.BaseDirectory;
    static readonly string Label = new DirectoryInfo(Folder).Name;
    static readonly object Gate = new object();
    static MediaPlayer player;
    static SystemMediaTransportControls controls;
    static bool second;
    static StorageFile FileInFixture(string name) {
        var op = StorageFile.GetFileFromPathAsync(Path.Combine(Folder, name));
        while (op.Status == AsyncStatus.Started) Thread.Sleep(10);
        return op.GetResults();
    }
    static void Track(bool alternate) {
        second = alternate;
        player.Source = MediaSource.CreateFromStorageFile(FileInFixture("silence.wav"));
        var u = controls.DisplayUpdater;
        u.Type = MediaPlaybackType.Music;
        u.MusicProperties.Title = Label + (second ? "-B" : "-A");
        u.MusicProperties.Artist = "XingXu fixture";
        u.MusicProperties.AlbumTitle = "SMTC test";
        u.Thumbnail = RandomAccessStreamReference.CreateFromFile(FileInFixture("cover.png"));
        u.Update();
        player.Play();
    }
    [MTAThread] static int Main(string[] args) {
        bool benchmark = args.Length == 1 && args[0] == "--benchmark";
        using (player = new MediaPlayer()) {
            player.IsLoopingEnabled = benchmark;
            player.CommandManager.IsEnabled = false;
            player.IsMuted = true;
            player.Volume = 0;
            controls = player.SystemMediaTransportControls;
            controls.IsPlayEnabled = controls.IsPauseEnabled = true;
            controls.IsNextEnabled = controls.IsPreviousEnabled = true;
            controls.IsEnabled = true;
            controls.ButtonPressed += (sender, e) => {
                lock (Gate) {
                    if (e.Button == SystemMediaTransportControlsButton.Play) player.Play();
                    if (e.Button == SystemMediaTransportControlsButton.Pause) player.Pause();
                    if (e.Button == SystemMediaTransportControlsButton.Next || e.Button == SystemMediaTransportControlsButton.Previous) Track(!second);
                }
            };
            controls.PlaybackPositionChangeRequested += (sender,e) => {
                lock (Gate) player.PlaybackSession.Position = e.RequestedPlaybackPosition;
            };
            if (benchmark) {
                Track(true);
                Thread.Sleep(3500);
            }
            Track(false);
            var end = DateTime.UtcNow.AddSeconds(benchmark ? 600 : 75);
            while (DateTime.UtcNow < end && !File.Exists(Path.Combine(Folder,"stop"))) {
                lock (Gate) {
                    var s = player.PlaybackSession;
                    if (s.NaturalDuration > TimeSpan.Zero) {
                        controls.PlaybackStatus = s.PlaybackState == MediaPlaybackState.Playing ? MediaPlaybackStatus.Playing : MediaPlaybackStatus.Paused;
                        controls.UpdateTimelineProperties(new SystemMediaTransportControlsTimelineProperties {
                            StartTime=TimeSpan.Zero, MinSeekTime=TimeSpan.Zero, EndTime=s.NaturalDuration, MaxSeekTime=s.NaturalDuration, Position=s.Position
                        });
                    }
                }
                Thread.Sleep(150);
            }
            controls.IsEnabled = false;
            player.Pause();
        }
        return 0;
    }
}
