using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;

namespace CustomDock;

internal static class Menus
{
    private static readonly Uri Theme = new("pack://application:,,,/PresentationFramework.Fluent;component/Themes/Fluent.Dark.xaml");
    private static readonly FontFamily Font = new("Segoe UI Variable Text, Segoe UI"); // Else it takes the font of a symbol button.

    public static MenuItem Entry(string text, Action run, bool isChecked = false)
    {
        var entry = new MenuItem { Header = new TextBlock { Text = text }, IsChecked = isChecked };
        AutomationProperties.SetName(entry, text);
        entry.Click += (_, _) => run();
        return entry;
    }

    public static ContextMenu Open(UIElement target, PlacementMode placement, IEnumerable<Control> entries)
    {
        var menu = new ContextMenu { ItemsSource = entries, PlacementTarget = target, Placement = placement, FontFamily = Font, FontSize = 13 };
        menu.Resources.MergedDictionaries.Add(new ResourceDictionary { Source = Theme });
        menu.IsOpen = true;
        return menu;
    }
}
